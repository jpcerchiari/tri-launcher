//! Instâncias do Java Edition: cada uma tem sua própria pasta de jogo.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::{
    Error, Result,
    config::{self, Format, GameConfig},
    content::{Level, performance},
    error::IoContext,
    files,
    install::Installed,
    loaders::Loader,
    paths::safe_join,
    screenshots::background,
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    /// Código do amigo.
    pub friend: String,
    /// Identificador da instância no computador dele.
    pub instance: String,
    /// SHA-1 dos mods na última cópia.
    pub mods: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instance {
    /// Nome da pasta; não muda quando a instância é renomeada.
    #[serde(skip_deserializing, default)]
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub loader: Option<Loader>,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub jvm_args: Vec<String>,
    #[serde(default)]
    pub last_played: Option<u64>,
    /// Tempo de jogo, em segundos.
    #[serde(default)]
    pub played: u64,
    /// Quando um print virou o fundo. Sem isso, usa a paisagem.
    #[serde(default)]
    pub background: Option<u64>,
    /// Paisagem escolhida; sem ela, a interface sorteia uma pelo ID.
    pub biome: Option<String>,
    /// Último perfil de desempenho aplicado.
    #[serde(default)]
    pub performance: Option<Level>,
    /// De qual instância de um amigo os mods foram copiados.
    #[serde(default)]
    pub origin: Option<Origin>,
    /// Acompanha um modpack compartilhado por outra pessoa.
    #[serde(default)]
    pub follows: bool,
    /// A config universal ainda será aplicada, na primeira abertura.
    #[serde(default)]
    pub new: bool,
}

#[derive(Debug, Clone)]
pub struct Instances {
    root: PathBuf,
}

impl Instances {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub fn dir(&self, id: &str) -> Result<PathBuf> {
        safe_join(&self.root, id)
    }

    pub fn game_dir(&self, id: &str) -> Result<PathBuf> {
        Ok(self.dir(id)?.join("minecraft"))
    }

    /// As usadas por último vêm primeiro. Pastas sem um `instance.json` válido
    /// são ignoradas, nunca apagadas.
    pub fn list(&self) -> Result<Vec<Instance>> {
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e).at(&self.root),
        };
        let mut all: Vec<_> = entries
            .filter_map(|entry| self.get(entry.ok()?.file_name().to_str()?).ok())
            .collect();
        all.sort_by(|a, b| {
            b.last_played
                .cmp(&a.last_played)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(all)
    }

    pub fn get(&self, id: &str) -> Result<Instance> {
        let path = self.dir(id)?.join("instance.json");
        let bytes = fs::read(&path).map_err(|_| Error::UnknownInstance)?;
        let mut instance: Instance =
            serde_json::from_slice(&bytes).map_err(|source| Error::Json {
                origin: path.to_string_lossy().into_owned(),
                source,
            })?;
        id.clone_into(&mut instance.id);
        Ok(instance)
    }

    pub fn create(
        &self,
        name: &str,
        version: &str,
        loader: Option<Loader>,
        config: &GameConfig,
    ) -> Result<Instance> {
        let instance = Instance {
            id: self.free_id(name)?,
            name: name.trim().to_owned(),
            version: version.to_owned(),
            loader,
            memory_mb: config.memory_mb,
            jvm_args: config.jvm_args.clone(),
            last_played: None,
            played: 0,
            background: None,
            biome: None,
            performance: None,
            origin: None,
            follows: false,
            new: true,
        };
        self.save(&instance)?;
        Ok(instance)
    }

    pub fn save(&self, instance: &Instance) -> Result<()> {
        if instance.name.trim().is_empty() {
            return Err(Error::EmptyName);
        }
        files::write_json(&self.dir(&instance.id)?.join("instance.json"), instance)
    }

    pub fn mark_played(&self, id: &str) -> Result<()> {
        let mut instance = self.get(id)?;
        instance.last_played = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|time| time.as_secs());
        self.save(&instance)
    }

    pub fn add_played(&self, id: &str, time: Duration) -> Result<()> {
        let mut instance = self.get(id)?;
        instance.played += time.as_secs();
        self.save(&instance)
    }

    pub fn duplicate(&self, id: &str) -> Result<Instance> {
        let mut copy = self.get(id)?;
        copy.name = format!("{} (cópia)", copy.name);
        copy.id = self.free_id(&copy.name)?;
        copy.last_played = None;
        copy.played = 0;
        let source = self.game_dir(id)?;
        let target = self.dir(&copy.id)?;
        fs::create_dir_all(&target).at(&target)?;
        if source.exists() {
            copy_dir(&source, &self.game_dir(&copy.id)?)?;
        }
        if copy.background.is_some() {
            for small in [true, false] {
                let from = background(&self.dir(id)?, small);
                fs::copy(&from, background(&self.dir(&copy.id)?, small)).at(&from)?;
            }
        }
        // Sem isto, a cópia não saberia quais mods tem.
        let content = self.dir(id)?.join("content.json");
        if content.exists() {
            fs::copy(&content, target.join("content.json")).at(&content)?;
        }
        // Gravado por último: uma cópia interrompida não aparece na lista.
        self.save(&copy)?;
        Ok(copy)
    }

    /// Move para a lixeira do sistema, porque a pasta guarda os mundos.
    pub fn delete(&self, id: &str) -> Result<()> {
        self.get(id)?;
        trash::delete(self.dir(id)?).map_err(|e| Error::Trash(e.to_string()))
    }

    /// Aplica a config universal na primeira abertura de uma instância.
    pub fn first_run(
        &self,
        instance: &mut Instance,
        installed: &Installed,
        config: &GameConfig,
    ) -> Result<()> {
        if instance.new {
            let game_dir = self.game_dir(&instance.id)?;
            config.write_to(&game_dir, Format::of(installed)?)?;
            if let Some(level) = instance.performance {
                config::edit(&game_dir, |current| {
                    performance::options(level, current, config)
                        .into_iter()
                        .map(|(key, value)| (key, Some(value)))
                        .collect()
                })?;
            }
            if instance.origin.is_some() {
                // As boas-vindas do jogo esperam um clique antes de entrar no
                // mundo do amigo.
                let seen = Some("false".to_owned());
                config::edit(&game_dir, |_| vec![("onboardAccessibility".into(), seen)])?;
            }
            instance.new = false;
            self.save(instance)?;
        }
        Ok(())
    }

    /// Aplica a config universal a pedido, em uma instância que já existe.
    pub fn apply_config(
        &self,
        instance: &mut Instance,
        installed: &Installed,
        config: &GameConfig,
    ) -> Result<()> {
        config.write_to(&self.game_dir(&instance.id)?, Format::of(installed)?)?;
        if config.memory_mb.is_some() {
            instance.memory_mb = config.memory_mb;
        }
        if !config.jvm_args.is_empty() {
            instance.jvm_args.clone_from(&config.jvm_args);
        }
        instance.performance = None;
        instance.new = false;
        self.save(instance)
    }

    fn free_id(&self, name: &str) -> Result<String> {
        if name.trim().is_empty() {
            return Err(Error::EmptyName);
        }
        let slug = slug(name);
        let mut id = slug.clone();
        let mut number = 2;
        while self.dir(&id)?.exists() {
            id = format!("{slug}-{number}");
            number += 1;
        }
        Ok(id)
    }
}

/// Letra sem acento. O Java não abre pastas com acentos quando o sistema não
/// usa UTF-8.
fn plain(letter: char) -> char {
    match letter {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è'..='ë' | 'ē' | 'ę' | 'ě' => 'e',
        'ì'..='ï' | 'ī' => 'i',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ś' | 'š' => 's',
        'ź' | 'ż' | 'ž' => 'z',
        'ł' => 'l',
        other => other,
    }
}

fn slug(name: &str) -> String {
    let words: Vec<String> = name
        .to_lowercase()
        .chars()
        .map(plain)
        .collect::<String>()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    let slug: String = words.join("-").chars().take(48).collect();
    if slug.is_empty() {
        "instancia".to_owned()
    } else {
        slug
    }
}

fn copy_dir(source: &Path, target: &Path) -> Result<()> {
    fs::create_dir_all(target).at(target)?;
    for entry in fs::read_dir(source).at(source)? {
        let entry = entry.at(source)?;
        let (from, to) = (entry.path(), target.join(entry.file_name()));
        let kind = entry.file_type().at(&from)?;
        if kind.is_symlink() {
            let link = fs::read_link(&from).at(&from)?;
            std::os::unix::fs::symlink(link, &to).at(&to)?;
        } else if kind.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            fs::copy(&from, &to).at(&to)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instances_are_isolated() {
        let dir = tempfile::tempdir().unwrap();
        let all = Instances::new(dir.path().join("instances"));
        let config = GameConfig {
            memory_mb: Some(4096),
            ..GameConfig::default()
        };
        let a = all
            .create("Survival São João!", "26.4.1", None, &config)
            .unwrap();
        let b = all
            .create("Survival São João", "1.8.9", None, &config)
            .unwrap();
        assert_eq!(
            (a.id.as_str(), b.id.as_str()),
            ("survival-sao-joao", "survival-sao-joao-2")
        );
        assert_eq!(a.memory_mb, Some(4096));

        let saves = all.game_dir(&a.id).unwrap().join("saves/Mundo");
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("level.dat"), "a").unwrap();
        let copy = all.duplicate(&a.id).unwrap();
        fs::write(
            all.game_dir(&copy.id)
                .unwrap()
                .join("saves/Mundo/level.dat"),
            "b",
        )
        .unwrap();
        assert_eq!(fs::read_to_string(saves.join("level.dat")).unwrap(), "a");
        assert!(!all.game_dir(&b.id).unwrap().exists());

        all.mark_played(&b.id).unwrap();
        all.add_played(&b.id, Duration::from_secs(90)).unwrap();
        all.add_played(&b.id, Duration::from_secs(30)).unwrap();
        assert_eq!(all.get(&b.id).unwrap().played, 120);
        assert_eq!(all.get(&copy.id).unwrap().played, 0);
        let list = all.list().unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].id, b.id);
    }

    #[test]
    fn folders_have_no_accents() {
        assert_eq!(slug("Mansão do João (cópia)"), "mansao-do-joao-copia");
        assert_eq!(slug("Мир"), "instancia");
    }

    #[test]
    fn refuses_bad_names_and_ids() {
        let dir = tempfile::tempdir().unwrap();
        let all = Instances::new(dir.path());
        assert!(matches!(
            all.create("  ", "1.8.9", None, &GameConfig::default()),
            Err(Error::EmptyName)
        ));
        assert!(all.get("../fora").is_err());
        let id = all
            .create("../..", "1.8.9", None, &GameConfig::default())
            .unwrap()
            .id;
        assert_eq!(id, "instancia");
    }
}
