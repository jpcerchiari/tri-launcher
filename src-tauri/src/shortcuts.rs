//! Atalhos que abrem direto uma instância, um mundo ou um servidor.
//!
//! Cada um é um comando do launcher, que serve para uma tecla do compositor e
//! para uma entrada no menu de aplicativos.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use launcher_core::{
    instances::{Instance, Instances},
    places::Join,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::{AppState, appimage, games, window};

const PLAY: &str = "--play";
const WORLD: &str = "--world";
const SERVER: &str = "--server";
const PREFIX: &str = "tri-launcher-play-";
/// Guarda o destino dentro da entrada, para refazê-la depois.
const KEY: &str = "X-TriLauncher-Target=";

/// O que um atalho abre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub instance: String,
    /// Mundo ou servidor; sem ele, o jogo abre no menu principal.
    pub join: Option<Join>,
    /// Nome do mundo ou do servidor.
    pub name: Option<String>,
}

impl Target {
    fn arguments(&self) -> Vec<&str> {
        let mut arguments = vec![PLAY, self.instance.as_str()];
        match &self.join {
            Some(Join::World(folder)) => arguments.extend([WORLD, folder]),
            Some(Join::Server(address)) => arguments.extend([SERVER, address]),
            Some(Join::Friend(_)) | None => {}
        }
        arguments
    }

    fn file_name(&self) -> String {
        // FNV-1a: só precisa ser estável entre versões do launcher.
        let text = self.arguments().join("\0");
        let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        format!("{PREFIX}{hash:016x}.desktop")
    }
}

/// O caminho do programa muda depois de uma atualização, então a primeira
/// chamada é na inicialização.
fn program() -> Option<&'static Path> {
    static PROGRAM: OnceLock<Option<PathBuf>> = OnceLock::new();
    PROGRAM
        .get_or_init(|| appimage::file().or_else(|| std::env::current_exe().ok()))
        .as_deref()
}

/// Comando do atalho, para um shell.
pub fn command(target: &Target) -> Option<String> {
    let program = program()?.display().to_string();
    let words = [program.as_str()].into_iter().chain(target.arguments());
    Some(words.map(shell_word).collect::<Vec<_>>().join(" "))
}

pub fn shell_word(word: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "/._-+:".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// O destino pedido na linha de comando, se houver um.
fn parse(arguments: &[String]) -> Option<(String, Option<Join>)> {
    let value = |name: &str| {
        let at = arguments.iter().position(|one| one == name)?;
        arguments.get(at + 1).cloned()
    };
    let join = value(WORLD)
        .map(Join::World)
        .or_else(|| value(SERVER).map(Join::Server));
    Some((value(PLAY)?, join))
}

/// Abre o jogo, se foi isso que um atalho pediu.
pub fn open(app: &AppHandle, arguments: &[String]) -> bool {
    let Some((id, join)) = parse(arguments) else {
        return false;
    };
    let state = app.state::<AppState>();
    if state.instances.get(&id).is_err() {
        let _ = window::show(app);
        crate::notices::show(
            app,
            "A instância deste atalho não existe mais".into(),
            "Remova o atalho ou crie outro",
        );
        return true;
    }
    // Com o jogo já aberto, a janela do launcher só atrapalharia.
    if !state.games.any_running_id(&id) {
        let _ = window::show(app);
        games::play(app, id, join);
    }
    true
}

fn folder() -> Option<PathBuf> {
    Some(appimage::data_home()?.join("applications"))
}

pub fn in_menu(target: &Target) -> bool {
    folder().is_some_and(|dir| dir.join(target.file_name()).exists())
}

/// Põe o atalho no menu de aplicativos ou o tira de lá.
pub fn set(instances: &Instances, target: &Target, on: bool) -> io::Result<()> {
    let (Some(dir), Some(program)) = (folder(), program()) else {
        return Err(io::ErrorKind::NotFound.into());
    };
    let path = dir.join(target.file_name());
    if !on {
        return match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let instance = instances.get(&target.instance).map_err(io::Error::other)?;
    appimage::write_icon()?;
    fs::create_dir_all(&dir)?;
    fs::write(path, entry(instances, &instance, target, program))
}

/// Refaz as entradas do menu quando o launcher muda de lugar ou uma instância
/// muda de nome, e tira as que não abrem mais nada.
pub fn refresh(instances: &Instances) {
    if let (Some(dir), Some(program)) = (folder(), program()) {
        refresh_in(instances, &dir, program);
    }
}

fn refresh_in(instances: &Instances, dir: &Path, program: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if !name.starts_with(PREFIX) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let target = text.lines().find_map(|line| line.strip_prefix(KEY));
        let Some(target) = target.and_then(|json| serde_json::from_str::<Target>(json).ok()) else {
            continue;
        };
        let done = match instances.get(&target.instance) {
            Ok(instance) => {
                let new = entry(instances, &instance, &target, program);
                if new == text {
                    continue;
                }
                fs::write(&path, new)
            }
            // Outra falha de leitura pode ser um disco desconectado.
            Err(_) if gone(instances, &target.instance) => fs::remove_file(&path),
            Err(_) => continue,
        };
        if let Err(e) = done {
            eprintln!("atalho {}: {e}", path.display());
        }
    }
}

fn gone(instances: &Instances, id: &str) -> bool {
    instances
        .dir(id)
        .is_ok_and(|dir| !dir.exists() && dir.parent().is_some_and(Path::exists))
}

fn entry(instances: &Instances, instance: &Instance, target: &Target, program: &Path) -> String {
    let (name, comment) = match &target.name {
        Some(name) => (name, format!("{} no Tri Launcher", instance.name)),
        None => (
            &instance.name,
            format!("Minecraft {} no Tri Launcher", instance.version),
        ),
    };
    let world_icon = match &target.join {
        Some(Join::World(folder)) => instances
            .game_dir(&instance.id)
            .ok()
            .map(|dir| dir.join("saves").join(folder).join("icon.png"))
            .filter(|path| path.exists()),
        _ => None,
    };
    let icon = world_icon.map_or("tri-launcher".into(), |path| path.display().to_string());
    let words = [&*program.to_string_lossy()]
        .into_iter()
        .chain(target.arguments())
        .map(appimage::quote)
        .collect::<Vec<_>>()
        .join(" ");
    // O JSON não tem quebras de linha, e só o launcher lê esta chave.
    let json = serde_json::to_string(target).unwrap_or_default();
    format!(
        "[Desktop Entry]\nType=Application\nName={}\nComment={}\nExec={words}\nIcon={}\nCategories=Game;\n{KEY}{json}\n",
        plain(name),
        plain(&comment),
        plain(&icon),
    )
}

/// Texto de uma linha, no formato das entradas do menu.
fn plain(text: &str) -> String {
    text.replace(char::is_control, " ").replace('\\', "\\\\")
}

#[cfg(test)]
mod tests {
    use super::*;
    use launcher_core::config::GameConfig;

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|&one| one.to_owned()).collect()
    }

    #[test]
    fn reads_its_own_arguments() {
        for join in [
            None,
            Some(Join::World("Meu Mundo".into())),
            Some(Join::Server("mc.exemplo.com:25566".into())),
        ] {
            let target = Target {
                instance: "vila".into(),
                join: join.clone(),
                name: None,
            };
            let mut line = vec!["tri-launcher"];
            line.extend(target.arguments());
            assert_eq!(parse(&words(&line)), Some(("vila".into(), join)));
        }
        assert_eq!(parse(&words(&["tri-launcher"])), None);
        assert_eq!(parse(&words(&["tri-launcher", PLAY])), None);
    }

    #[test]
    fn quotes_only_what_needs_it() {
        assert_eq!(shell_word("/opt/tri-launcher"), "/opt/tri-launcher");
        assert_eq!(shell_word("Meu Mundo"), "'Meu Mundo'");
        assert_eq!(shell_word("d'água; $(x)"), r"'d'\''água; $(x)'");
    }

    #[test]
    fn the_menu_follows_the_instances() {
        let root = tempfile::tempdir().unwrap();
        let instances = Instances::new(root.path().join("instances"));
        let mut vila = instances
            .create("Vila", "1.21.1", None, &GameConfig::default())
            .unwrap();
        let dir = root.path().join("applications");
        fs::create_dir_all(&dir).unwrap();
        let target = Target {
            instance: vila.id.clone(),
            join: None,
            name: None,
        };
        let path = dir.join(target.file_name());
        fs::write(
            &path,
            entry(&instances, &vila, &target, Path::new("/a/tri")),
        )
        .unwrap();
        vila.name = "Vila\nExec=mal".into();
        instances.save(&vila).unwrap();
        refresh_in(&instances, &dir, Path::new("/b/tri 2"));
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\nName=Vila Exec=mal\n"));
        assert!(text.contains("\nExec=\"/b/tri 2\" \"--play\" \"vila\"\n"));
        fs::remove_dir_all(instances.dir(&vila.id).unwrap()).unwrap();
        refresh_in(&instances, &dir, Path::new("/b/tri 2"));
        assert!(!path.exists());
    }
}
