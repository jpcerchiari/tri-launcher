//! Preferências do próprio launcher (não confundir com a config universal do jogo).

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{Result, bedrock::Bedrock, files};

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
    pub sounds: bool,
    /// Não mostra o jogo aberto no Discord.
    pub hide_activity: bool,
    /// Não mostra avisos por cima do jogo.
    pub hide_notices: bool,
    pub bedrock: Bedrock,
    /// Última versão do launcher cujas novidades a pessoa viu.
    pub seen_version: Option<String>,
}

impl Settings {
    pub fn load(path: &Path) -> Result<Self> {
        files::read_or_default(path)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        files::write_json(path, self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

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
            ..Settings::default()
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
