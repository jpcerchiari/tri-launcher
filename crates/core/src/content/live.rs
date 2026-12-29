//! Mudanças pedidas com o jogo aberto.
//!
//! Texturas e shaders entram na pasta na hora. Mods são baixados e esperam o
//! jogo fechar, porque ele só os lê ao abrir.

use std::{collections::BTreeMap, fs, path::Path};

use serde::{Deserialize, Serialize};

use super::{Change, Content, Item, Report, State};
use crate::{
    Error, Result, error::IoContext, files, instances::Instance, loaders::Kind,
    modrinth::ProjectType,
};

/// Tecla com que o Iris recarrega o shader, se a pessoa não a trocou.
const RELOAD_KEY: &str = "key.keyboard.r";

/// Mods à espera de o jogo fechar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pending {
    pub add: Vec<Queued>,
    /// Caminhos dos itens que vão sair.
    pub remove: Vec<String>,
    /// Caminhos dos mods que vão ser ativados ou desativados.
    pub switch: BTreeMap<String, bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Queued {
    #[serde(flatten)]
    pub item: Item,
    /// Item que ele substitui.
    #[serde(default)]
    pub replaces: Option<String>,
}

impl Pending {
    pub fn is_empty(&self) -> bool {
        self.add.is_empty() && self.remove.is_empty() && self.switch.is_empty()
    }

    /// Conteúdo que a instância terá depois que o jogo fechar.
    fn apply_to(&self, state: &State) -> State {
        let mut new = state.clone();
        new.items
            .retain(|item| item.from_pack || !self.remove.contains(&item.path));
        for item in &mut new.items {
            if let Some(enabled) = self.switch.get(&item.path)
                && item.can_switch().is_ok()
            {
                item.disabled = !enabled;
            }
        }
        for queued in &self.add {
            new.items.retain(|item| {
                item.path != queued.item.path && Some(&item.path) != queued.replaces.as_ref()
            });
            new.items.push(queued.item.clone());
        }
        new
    }
}

/// Resultado de uma mudança com o jogo aberto.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Outcome {
    /// Há mods que só entram quando o jogo abrir de novo.
    pub queued: bool,
    /// Tecla que faz o jogo trocar de shader agora.
    pub reload_key: Option<String>,
    /// Projeto do Modrinth que falta para usar shaders.
    pub missing: Option<&'static str>,
}

impl Content {
    pub fn pending(&self, id: &str) -> Result<Pending> {
        files::read_or_default(&self.instances.dir(id)?.join("pending.json"))
    }

    fn save_pending(&self, id: &str, pending: &Pending) -> Result<()> {
        let path = self.instances.dir(id)?.join("pending.json");
        if pending.is_empty() {
            return super::remove_file(&path);
        }
        files::write_json(&path, pending)
    }

    /// Instala com o jogo aberto. O que não puder entrar agora fica à espera.
    pub async fn add_running(
        &self,
        id: &str,
        project: &str,
        report: Report<'_>,
    ) -> Result<Outcome> {
        let instance = self.instances.get(id)?;
        let mut pending = self.pending(id)?;
        let old = self.state(id)?;
        let picked = self
            .pick(&instance, &pending.apply_to(&old), project, report)
            .await?;
        let (mods, packs): (Vec<Queued>, Vec<Queued>) = picked
            .into_iter()
            .partition(|queued| queued.item.kind == ProjectType::Mod);
        let shader = packs
            .iter()
            .find(|queued| queued.item.kind == ProjectType::Shader)
            .map(|queued| queued.item.path.clone());
        let mut outcome = Outcome {
            queued: !mods.is_empty(),
            ..Outcome::default()
        };
        if !packs.is_empty() {
            let new = Pending {
                add: packs,
                ..Pending::default()
            }
            .apply_to(&old);
            self.commit(instance, old, new, Change::default()).await?;
        }
        if !mods.is_empty() {
            for queued in mods {
                pending.add.retain(|one| {
                    one.item.path != queued.item.path
                        && Some(&one.item.path) != queued.replaces.as_ref()
                });
                pending.remove.retain(|path| *path != queued.item.path);
                pending.switch.retain(|path, _| {
                    *path != queued.item.path && Some(path) != queued.replaces.as_ref()
                });
                pending.add.push(queued);
            }
            self.save_pending(id, &pending)?;
        }
        if let Some(path) = shader {
            let used = self.use_shader(id, &path)?;
            outcome.reload_key = used.reload_key;
            outcome.missing = used.missing;
        }
        Ok(outcome)
    }

    /// Remove com o jogo aberto, ou desiste do que estava à espera.
    pub async fn remove_running(&self, id: &str, path: &str) -> Result<()> {
        let mut pending = self.pending(id)?;
        if pending.add.iter().any(|queued| queued.item.path == path) {
            pending.add.retain(|queued| queued.item.path != path);
            // Bibliotecas não ficam sem um mod que as tenha pedido.
            if pending.add.iter().all(|queued| queued.item.dependency) {
                pending.add.clear();
            }
            return self.save_pending(id, &pending);
        }
        if pending.remove.iter().any(|one| one == path) {
            pending.remove.retain(|one| one != path);
            return self.save_pending(id, &pending);
        }
        let state = self.state(id)?;
        let Some(item) = state.items.iter().find(|item| item.path == path) else {
            return Ok(());
        };
        if item.from_pack {
            return Err(Error::PackItem);
        }
        if item.kind != ProjectType::Mod {
            return self.remove(id, path).await;
        }
        pending.switch.remove(path);
        pending.remove.push(path.to_owned());
        self.save_pending(id, &pending)
    }

    /// Ativa ou desativa um mod quando o jogo fechar.
    pub fn switch_running(&self, id: &str, path: &str, enabled: bool) -> Result<()> {
        let state = self.state(id)?;
        let Some(item) = state.items.iter().find(|item| item.path == path) else {
            return Ok(());
        };
        item.can_switch()?;
        let mut pending = self.pending(id)?;
        if item.disabled == enabled {
            pending.switch.insert(path.to_owned(), enabled);
        } else {
            pending.switch.remove(path);
        }
        self.save_pending(id, &pending)
    }

    /// Aplica o que esperava o jogo fechar. Se ele não abrir depois, a mudança
    /// é desfeita como em uma atualização.
    pub async fn apply_pending(&self, id: &str) -> Result<bool> {
        let pending = self.pending(id)?;
        if pending.is_empty() {
            return Ok(false);
        }
        let old = self.state(id)?;
        let new = pending.apply_to(&old);
        if new != old {
            let change = Change {
                trial: true,
                ..Change::default()
            };
            self.commit(self.instances.get(id)?, old, new, change)
                .await?;
        }
        self.save_pending(id, &Pending::default())?;
        Ok(true)
    }

    /// Escolhe o shader na configuração do Iris, que a lê ao recarregar.
    pub fn use_shader(&self, id: &str, path: &str) -> Result<Outcome> {
        let instance = self.instances.get(id)?;
        let game_dir = self.instances.game_dir(id)?;
        let name = path
            .strip_prefix("shaderpacks/")
            .filter(|name| !name.contains('/'))
            .ok_or_else(|| Error::UnsafePath(path.to_owned()))?;
        let Some(shaders) = shader_mod(&instance) else {
            return Err(Error::NeedsLoader);
        };
        let file = game_dir
            .join("config")
            .join(format!("{shaders}.properties"));
        // O mod cria o arquivo quando abre; sem ele, ainda não está em uso.
        let running = file.exists();
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e).at(&file),
        };
        files::write(&file, select_shader(&text, name).as_bytes())?;
        let installed = running || has_shader_mod(&game_dir) || {
            let waiting = self.pending(id)?;
            waiting.add.iter().any(|one| is_shader_mod(&one.item.path))
        };
        Ok(Outcome {
            queued: false,
            reload_key: (running && has_shader_mod(&game_dir)).then(|| reload_key(&game_dir)),
            missing: (!installed).then_some(shaders),
        })
    }

    /// Shader escolhido no Iris, se ele estiver ligado.
    pub fn shader(&self, id: &str) -> Result<Option<String>> {
        let instance = self.instances.get(id)?;
        let Some(shaders) = shader_mod(&instance) else {
            return Ok(None);
        };
        let file = self
            .instances
            .game_dir(id)?
            .join("config")
            .join(format!("{shaders}.properties"));
        let text = fs::read_to_string(file).unwrap_or_default();
        let value = |key: &str| {
            text.lines()
                .filter_map(|line| line.split_once('='))
                .find(|(name, _)| name.trim() == key)
                .map(|(_, value)| unescape(value.trim()))
        };
        if value("enableShaders").as_deref() == Some("false") {
            return Ok(None);
        }
        Ok(value("shaderPack")
            .filter(|name| !name.is_empty())
            .map(|name| format!("shaderpacks/{name}")))
    }
}

/// Mod que abre shaders em cada loader, pelo nome no Modrinth.
fn shader_mod(instance: &Instance) -> Option<&'static str> {
    Some(match instance.loader.as_ref()?.kind {
        Kind::Forge => "oculus",
        _ => "iris",
    })
}

fn is_shader_mod(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    name.ends_with(".jar") && (name.starts_with("iris") || name.starts_with("oculus"))
}

fn has_shader_mod(game_dir: &Path) -> bool {
    fs::read_dir(game_dir.join("mods"))
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| entry.file_name().to_str().is_some_and(is_shader_mod))
}

fn reload_key(game_dir: &Path) -> String {
    let text = fs::read_to_string(game_dir.join("options.txt")).unwrap_or_default();
    text.lines()
        .find_map(|line| line.strip_prefix("key_iris.keybind.reload:"))
        .unwrap_or(RELOAD_KEY)
        .to_owned()
}

/// Troca o shader em um arquivo `.properties`, preservando o resto.
fn select_shader(text: &str, name: &str) -> String {
    let mut out: Vec<String> = text
        .lines()
        .filter(|line| {
            let key = line.split('=').next().unwrap_or_default().trim();
            key != "shaderPack" && key != "enableShaders"
        })
        .map(str::to_owned)
        .collect();
    out.push(format!("shaderPack={}", escape(name)));
    out.push("enableShaders=true".into());
    out.join("\n") + "\n"
}

/// O Java lê esses arquivos em Latin-1 e trata `\` como escape.
fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(c),
            _ => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    out.push_str(&format!("\\u{unit:04X}"));
                }
            }
        }
    }
    out
}

fn unescape(text: &str) -> String {
    let mut units = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            units.extend(c.encode_utf16(&mut [0; 2]).iter());
            continue;
        }
        match chars.next() {
            Some('u') => {
                let code: String = chars.by_ref().take(4).collect();
                units.extend(u16::from_str_radix(&code, 16));
            }
            Some(other) => units.extend(other.encode_utf16(&mut [0; 2]).iter()),
            None => {}
        }
    }
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str, from_pack: bool) -> Item {
        Item {
            kind: ProjectType::Mod,
            title: path.into(),
            path: path.into(),
            sha1: "a".repeat(40),
            project: None,
            version: None,
            version_number: String::new(),
            dependency: false,
            from_pack,
            disabled: false,
        }
    }

    #[test]
    fn waiting_changes_never_take_out_modpack_items() {
        let state = State {
            pack: None,
            items: vec![
                item("mods/do-pack.jar", true),
                item("mods/meu-1.jar", false),
                item("mods/outro.jar", false),
            ],
        };
        let pending = Pending {
            add: vec![Queued {
                item: item("mods/meu-2.jar", false),
                replaces: Some("mods/meu-1.jar".into()),
            }],
            remove: vec!["mods/do-pack.jar".into(), "mods/outro.jar".into()],
            switch: [("mods/do-pack.jar".into(), false)].into(),
        };
        let new = pending.apply_to(&state);
        assert!(new.items.iter().all(|item| !item.disabled));
        let paths: Vec<_> = new.items.into_iter().map(|item| item.path).collect();
        assert_eq!(paths, ["mods/do-pack.jar", "mods/meu-2.jar"]);
    }

    #[test]
    fn selecting_a_shader_keeps_the_other_options() {
        let text =
            "#Iris\nmaxShadowRenderDistance=32\nshaderPack=Antigo.zip\nenableShaders=false\n";
        let name = "Água § v1.zip";
        let new = select_shader(text, name);
        assert_eq!(
            new,
            "#Iris\nmaxShadowRenderDistance=32\nshaderPack=\\u00C1gua \\u00A7 v1.zip\nenableShaders=true\n"
        );
        assert_eq!(unescape(&escape(name)), name);
        assert_eq!(unescape(&escape("a\\b😀")), "a\\b😀");
    }
}
