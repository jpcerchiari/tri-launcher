//! Formatos publicados pela Mojang: lista de versões e descrição de cada uma.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

pub const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub latest: Latest,
    pub versions: Vec<ManifestEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Latest {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub sha1: String,
    pub release_time: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    pub main_class: String,
    #[serde(default)]
    pub release_time: String,
    pub arguments: Option<Arguments>,
    /// Formato anterior à 1.13.
    pub minecraft_arguments: Option<String>,
    pub libraries: Vec<Library>,
    pub asset_index: Option<AssetIndexRef>,
    pub downloads: Option<VersionDownloads>,
    pub java_version: Option<JavaVersion>,
    pub logging: Option<Logging>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Arguments {
    pub game: Vec<Argument>,
    pub jvm: Vec<Argument>,
    #[serde(rename = "default-user-jvm")]
    pub default_user_jvm: Vec<Argument>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Argument {
    Plain(String),
    Conditional {
        #[serde(default)]
        rules: Vec<Rule>,
        value: OneOrMany,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub action: Action,
    pub os: Option<OsRule>,
    #[serde(default)]
    pub features: HashMap<String, bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Allow,
    Disallow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OsRule {
    pub name: Option<String>,
    pub arch: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Library {
    pub name: String,
    pub downloads: Option<LibraryDownloads>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub natives: HashMap<String, String>,
    /// Repositório maven, no formato usado pelos loaders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha1: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Falso em bibliotecas que o Forge antigo só usa no servidor.
    #[serde(default = "yes", rename = "clientreq")]
    pub client_req: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryDownloads {
    pub artifact: Option<LibraryFile>,
    #[serde(default)]
    pub classifiers: HashMap<String, LibraryFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryFile {
    pub path: String,
    #[serde(flatten)]
    pub file: RemoteFile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteFile {
    pub url: String,
    pub sha1: String,
    pub size: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetIndexRef {
    pub id: String,
    #[serde(flatten)]
    pub file: RemoteFile,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionDownloads {
    pub client: RemoteFile,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersion {
    pub component: String,
    pub major_version: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Logging {
    pub client: Option<LoggingClient>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LoggingClient {
    pub argument: String,
    pub file: LoggingFile,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LoggingFile {
    pub id: String,
    #[serde(flatten)]
    pub file: RemoteFile,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetIndex {
    pub objects: HashMap<String, AssetObject>,
    #[serde(default, rename = "virtual")]
    pub is_virtual: bool,
    #[serde(default)]
    pub map_to_resources: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetObject {
    pub hash: String,
    pub size: u64,
}

/// A última regra que se aplica decide; sem regras, vale para todos.
pub fn allowed(rules: &[Rule], features: &[&str]) -> bool {
    let mut result = rules.is_empty();
    for rule in rules {
        let os_matches = rule.os.as_ref().is_none_or(|os| {
            os.name.as_deref().is_none_or(|name| name == "linux")
                && os.arch.as_deref().is_none_or(|arch| match arch {
                    "x86" => cfg!(target_arch = "x86"),
                    "arm64" => cfg!(target_arch = "aarch64"),
                    other => other == std::env::consts::ARCH,
                })
        });
        let features_match = rule
            .features
            .iter()
            .all(|(name, wanted)| features.contains(&name.as_str()) == *wanted);
        if os_matches && features_match {
            result = rule.action == Action::Allow;
        }
    }
    result
}

/// Achata uma lista de argumentos, mantendo só os que valem aqui.
pub fn flatten<'a>(args: &'a [Argument], features: &[&str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    for arg in args {
        match arg {
            Argument::Plain(value) => out.push(value.as_str()),
            Argument::Conditional { rules, value } if allowed(rules, features) => match value {
                OneOrMany::One(value) => out.push(value),
                OneOrMany::Many(values) => out.extend(values.iter().map(String::as_str)),
            },
            Argument::Conditional { .. } => {}
        }
    }
    out
}

impl Version {
    /// O LWJGL 2 foi usado até a 1.12.
    pub fn uses_lwjgl2(&self) -> bool {
        self.libraries
            .iter()
            .any(|library| library.name.starts_with("org.lwjgl.lwjgl:lwjgl:"))
    }
}

impl Library {
    /// Bibliotecas nativas que precisam ser extraídas (até a 1.18).
    pub fn native(&self) -> Option<&LibraryFile> {
        let classifier = self.natives.get("linux")?.replace("${arch}", "64");
        self.downloads.as_ref()?.classifiers.get(&classifier)
    }

    pub fn artifact(&self) -> Option<&LibraryFile> {
        self.downloads.as_ref()?.artifact.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(json: &str) -> Vec<Rule> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn last_matching_rule_wins() {
        assert!(allowed(&[], &[]));
        assert!(allowed(
            &rules(r#"[{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]"#),
            &[]
        ));
        assert!(!allowed(
            &rules(r#"[{"action":"allow"},{"action":"disallow","os":{"name":"linux"}}]"#),
            &[]
        ));
        assert!(!allowed(
            &rules(r#"[{"action":"allow","os":{"name":"windows"}}]"#),
            &[]
        ));
    }

    #[test]
    fn arguments_follow_features() {
        let args: Vec<Argument> = serde_json::from_str(
            r#"["--a",{"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"},
                {"rules":[{"action":"allow","os":{"name":"linux"}}],"value":["--b","c"]}]"#,
        )
        .unwrap();
        assert_eq!(flatten(&args, &[]), ["--a", "--b", "c"]);
        assert_eq!(
            flatten(&args, &["is_demo_user"]),
            ["--a", "--demo", "--b", "c"]
        );
    }
}
