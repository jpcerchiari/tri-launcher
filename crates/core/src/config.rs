//! Config universal: preferências do jogo aplicadas às instâncias novas.

use std::{collections::BTreeMap, fs::File, path::Path};

use serde::{Deserialize, Serialize};

use crate::{Error, Result, error::IoContext, files, install::Installed, keys::legacy_code};

/// Um campo vazio deixa o padrão do próprio jogo.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameConfig {
    /// Ação (`key.sneak`) e tecla (`key.keyboard.left.control`).
    pub keys: BTreeMap<String, String>,
    pub language: Option<String>,
    /// De 0 a 1; o jogo mostra o dobro, em porcentagem.
    pub mouse_sensitivity: Option<f32>,
    /// Em graus, de 30 a 110.
    pub fov: Option<u32>,
    pub render_distance: Option<u32>,
    pub max_fps: Option<u32>,
    pub gui_scale: Option<u32>,
    pub vsync: Option<bool>,
    pub fullscreen: Option<bool>,
    /// Categoria (`master`) e volume de 0 a 1.
    pub volumes: BTreeMap<String, f32>,
    pub memory_mb: Option<u32>,
    pub jvm_args: Vec<String>,
}

/// O que muda no `options.txt` entre as versões.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    /// Sem este número, o jogo trata o arquivo como muito antigo e o converte.
    pub data_version: Option<u32>,
    /// Até a 1.12, teclas são códigos numéricos.
    pub numeric_keys: bool,
    /// Até a 1.10, o idioma é `pt_BR`.
    pub uppercase_region: bool,
}

impl Format {
    pub fn of(installed: &Installed) -> Result<Self> {
        let version = &installed.version;
        let numeric_keys = version.uses_lwjgl2();
        let data_version = if numeric_keys {
            None
        } else {
            // A 1.13 ainda não informava o número dentro do jogo.
            Some(read_data_version(installed.client_jar())?.unwrap_or(
                match installed.minecraft.as_str() {
                    "1.13.1" => 1628,
                    "1.13.2" => 1631,
                    _ => 1519,
                },
            ))
        };
        Ok(Self {
            data_version,
            numeric_keys,
            uppercase_region: version.release_time.as_str() < "2016-08-10",
        })
    }
}

fn read_data_version(jar: &Path) -> Result<Option<u32>> {
    #[derive(Deserialize)]
    struct Info {
        world_version: u32,
    }
    let zip_error = |source| Error::Zip {
        path: jar.to_owned(),
        source,
    };
    let mut archive = zip::ZipArchive::new(File::open(jar).at(jar)?).map_err(zip_error)?;
    match archive.by_name("version.json") {
        Ok(entry) => Ok(serde_json::from_reader::<_, Info>(entry)
            .ok()
            .map(|info| info.world_version)),
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(e) => Err(zip_error(e)),
    }
}

impl GameConfig {
    /// Aplica a config sobre um `options.txt`, preservando o que ela não define.
    pub fn apply(&self, current: &str, format: Format) -> String {
        let mut lines: Vec<(String, String)> = current
            .lines()
            .filter_map(|line| line.split_once(':'))
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();
        let mut set = |key: &str, value: String| match lines.iter_mut().find(|(k, _)| k == key) {
            Some(line) => line.1 = value,
            None => lines.push((key.to_owned(), value)),
        };

        let versioned = current.lines().any(|line| line.starts_with("version:"));
        if let (false, Some(version)) = (versioned, format.data_version) {
            set("version", version.to_string());
        }
        if let Some(language) = &self.language {
            set("lang", region(language, format.uppercase_region));
        }
        if let Some(value) = self.mouse_sensitivity {
            set("mouseSensitivity", value.to_string());
        }
        if let Some(degrees) = self.fov {
            set("fov", ((degrees as f32 - 70.0) / 40.0).to_string());
        }
        let numbers = [
            ("renderDistance", self.render_distance),
            ("maxFps", self.max_fps),
            ("guiScale", self.gui_scale),
        ];
        for (key, value) in numbers {
            if let Some(value) = value {
                set(key, value.to_string());
            }
        }
        for (key, value) in [("enableVsync", self.vsync), ("fullscreen", self.fullscreen)] {
            if let Some(value) = value {
                set(key, value.to_string());
            }
        }
        for (category, volume) in &self.volumes {
            set(&format!("soundCategory_{category}"), volume.to_string());
        }
        for (action, key) in &self.keys {
            let value = if format.numeric_keys {
                legacy_code(key).map(|code| code.to_string())
            } else {
                Some(key.clone())
            };
            // Uma tecla que não existia na versão fica com o padrão do jogo.
            if let Some(value) = value {
                set(&format!("key_{action}"), value);
            }
        }
        lines
            .into_iter()
            .map(|(key, value)| format!("{key}:{value}\n"))
            .collect()
    }

    /// Grava no `options.txt` da pasta do jogo, guardando antes uma cópia do
    /// arquivo que já existir em `options.txt.bak`.
    pub fn write_to(&self, game_dir: &Path, format: Format) -> Result<()> {
        let path = game_dir.join("options.txt");
        let current = match std::fs::read_to_string(&path) {
            Ok(text) => {
                files::write(&game_dir.join("options.txt.bak"), text.as_bytes())?;
                text
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e).at(&path),
        };
        files::write(&path, self.apply(&current, format).as_bytes())
    }
}

fn read_options(path: &Path) -> Result<String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        other => other.at(path),
    }
}

/// Uma linha do `options.txt`; `None` indica que ela não existe.
pub type Line = (String, Option<String>);

/// Valores atuais das linhas que serão trocadas.
pub fn current(game_dir: &Path, changes: &[Line]) -> Result<Vec<Line>> {
    let text = read_options(&game_dir.join("options.txt"))?;
    let find = |key: &str| {
        text.lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(k, _)| *k == key)
            .map(|(_, value)| value.to_owned())
    };
    Ok(changes
        .iter()
        .map(|(key, _)| (key.clone(), find(key)))
        .collect())
}

/// Troca linhas do `options.txt`, preservando as outras.
pub fn edit(game_dir: &Path, changes: impl FnOnce(&str) -> Vec<Line>) -> Result<()> {
    let path = game_dir.join("options.txt");
    let text = read_options(&path)?;
    let changes = changes(&text);
    if changes.is_empty() {
        return Ok(());
    }
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    for (key, value) in changes {
        let index = lines
            .iter()
            .position(|line| line.split_once(':').is_some_and(|(k, _)| k == key));
        match (index, value) {
            (Some(index), Some(value)) => lines[index] = format!("{key}:{value}"),
            (Some(index), None) => {
                lines.remove(index);
            }
            (None, Some(value)) => lines.push(format!("{key}:{value}")),
            (None, None) => {}
        }
    }
    let text: String = lines.into_iter().map(|line| line + "\n").collect();
    files::write(&path, text.as_bytes())
}

fn region(language: &str, uppercase: bool) -> String {
    match language.split_once('_') {
        Some((lang, region)) if uppercase => format!("{lang}_{}", region.to_uppercase()),
        _ => language.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: Format = Format {
        data_version: Some(5141),
        numeric_keys: false,
        uppercase_region: false,
    };
    const OLD: Format = Format {
        data_version: None,
        numeric_keys: true,
        uppercase_region: true,
    };

    fn config() -> GameConfig {
        GameConfig {
            keys: BTreeMap::from([("key.sneak".into(), "key.keyboard.left.control".into())]),
            language: Some("pt_br".into()),
            fov: Some(90),
            ..GameConfig::default()
        }
    }

    #[test]
    fn writes_each_version_in_its_own_format() {
        assert_eq!(
            config().apply("", NEW),
            "version:5141\nlang:pt_br\nfov:0.5\nkey_key.sneak:key.keyboard.left.control\n"
        );
        assert_eq!(
            config().apply("", OLD),
            "lang:pt_BR\nfov:0.5\nkey_key.sneak:29\n"
        );
    }

    #[test]
    fn keeps_what_it_does_not_define_and_makes_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("options.txt");
        let before = "version:5000\nfov:0.0\nresourcePacks:[\"a:b\"]\n";
        std::fs::write(&path, before).unwrap();
        config().write_to(dir.path(), NEW).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "version:5000\nfov:0.5\nresourcePacks:[\"a:b\"]\nlang:pt_br\nkey_key.sneak:key.keyboard.left.control\n"
        );
        let backup = std::fs::read_to_string(dir.path().join("options.txt.bak")).unwrap();
        assert_eq!(backup, before);
    }
}
