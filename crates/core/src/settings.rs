//! Preferências do próprio launcher (não confundir com a config universal do jogo).

use std::{fs, io, io::Write, path::Path};

use serde::{Deserialize, Serialize};

use crate::{Result, error::IoContext};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
}

impl Settings {
    /// Lê as preferências. Um arquivo ausente resulta nos valores padrão; um
    /// arquivo inválido é guardado como `.invalid` para não ser sobrescrito.
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e).at(path),
        };
        match serde_json::from_slice(&bytes) {
            Ok(settings) => Ok(settings),
            Err(_) => {
                fs::rename(path, path.with_extension("json.invalid")).at(path)?;
                Ok(Self::default())
            }
        }
    }

    /// Grava em um arquivo temporário e renomeia, para que uma queda no meio
    /// da escrita nunca deixe o arquivo pela metade.
    pub fn save(&self, path: &Path) -> Result<()> {
        let json = serde_json::to_vec_pretty(self).expect("as preferências sempre viram JSON");
        let tmp = path.with_extension("json.tmp");
        let write = || -> io::Result<()> {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            let mut file = fs::File::create(&tmp)?;
            file.write_all(&json)?;
            file.sync_all()?;
            fs::rename(&tmp, path)
        };
        write().at(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let settings = Settings::load(&dir.path().join("settings.json")).unwrap();
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn survives_a_round_trip_in_a_new_directory() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("novo/settings.json");
        let settings = Settings {
            theme: Theme::Light,
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path).unwrap(), settings);
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn invalid_file_is_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, "{ quebrado").unwrap();
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());
        let kept = fs::read_to_string(dir.path().join("settings.json.invalid")).unwrap();
        assert_eq!(kept, "{ quebrado");
    }
}
