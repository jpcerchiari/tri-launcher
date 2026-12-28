//! Skin e capa das contas, pelo perfil público do Minecraft.

use std::path::PathBuf;

use base64::{Engine, prelude::BASE64_STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Error, Result, files, paths::safe_join};

const PROFILE: &str = "https://sessionserver.mojang.com/session/minecraft/profile";
const TEXTURES: &str = "textures.minecraft.net";
const MAX_BYTES: usize = 1 << 20;

/// Texturas em `data:` para a interface, sem pedidos dela à rede.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Skin {
    pub skin: Option<String>,
    pub cape: Option<String>,
    /// Modelo de braços finos.
    pub slim: bool,
}

pub struct Skins {
    client: reqwest::Client,
    dir: PathBuf,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Textures {
    skin: Option<String>,
    cape: Option<String>,
    slim: bool,
}

impl Skins {
    pub fn new(client: reqwest::Client, dir: PathBuf) -> Self {
        Self { client, dir }
    }

    /// A última skin baixada, para aparecer na hora e sem internet.
    pub fn cached(&self, uuid: &str) -> Result<Option<Skin>> {
        files::read_or_default(&self.path(uuid)?)
    }

    pub async fn fetch(&self, uuid: &str) -> Result<Skin> {
        let path = self.path(uuid)?;
        let response = self.client.get(format!("{PROFILE}/{uuid}")).send().await?;
        let body = response.error_for_status()?.bytes().await?;
        // Um perfil desconhecido vem sem corpo e fica sem skin.
        let textures = textures(&serde_json::from_slice(&body).unwrap_or_default());
        let skin = Skin {
            skin: self.image(textures.skin).await?,
            cape: self.image(textures.cape).await?,
            slim: textures.slim,
        };
        files::write_json(&path, &skin)?;
        Ok(skin)
    }

    async fn image(&self, url: Option<String>) -> Result<Option<String>> {
        let Some(url) = url else { return Ok(None) };
        let response = self.client.get(url).send().await?.error_for_status()?;
        let bytes = response.bytes().await?;
        let png = bytes.len() <= MAX_BYTES && bytes.starts_with(b"\x89PNG");
        Ok(png.then(|| format!("data:image/png;base64,{}", BASE64_STANDARD.encode(&bytes))))
    }

    fn path(&self, uuid: &str) -> Result<PathBuf> {
        if uuid.is_empty() || !uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
            return Err(Error::UnsafePath(uuid.to_owned()));
        }
        safe_join(&self.dir, &format!("{uuid}.json"))
    }
}

fn textures(profile: &Value) -> Textures {
    let encoded = profile["properties"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|property| property["name"] == "textures")
        .and_then(|property| property["value"].as_str());
    let decoded: Value = encoded
        .and_then(|value| BASE64_STANDARD.decode(value).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    // Os endereços vêm em http; só o servidor de texturas é aceito, por https.
    let url = |kind: &str| {
        let url = reqwest::Url::parse(decoded["textures"][kind]["url"].as_str()?).ok()?;
        (url.host_str() == Some(TEXTURES)).then(|| format!("https://{TEXTURES}{}", url.path()))
    };
    Textures {
        skin: url("SKIN"),
        cape: url("CAPE"),
        slim: decoded["textures"]["SKIN"]["metadata"]["model"] == "slim",
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn profile(textures: Value) -> Value {
        let value = BASE64_STANDARD.encode(json!({ "textures": textures }).to_string());
        json!({ "properties": [{ "name": "textures", "value": value }] })
    }

    #[test]
    fn reads_the_textures_of_a_profile() {
        let found = textures(&profile(json!({
            "SKIN": {
                "url": "http://textures.minecraft.net/texture/abc",
                "metadata": { "model": "slim" },
            },
            "CAPE": { "url": "http://textures.minecraft.net/texture/def" },
        })));
        assert_eq!(
            found,
            Textures {
                skin: Some("https://textures.minecraft.net/texture/abc".into()),
                cape: Some("https://textures.minecraft.net/texture/def".into()),
                slim: true,
            }
        );
        assert_eq!(textures(&Value::Null), Textures::default());
    }

    #[test]
    fn refuses_other_servers_and_strange_ids() {
        let found = textures(&profile(
            json!({ "SKIN": { "url": "http://example.com/x" } }),
        ));
        assert_eq!(found.skin, None);
        let skins = Skins::new(reqwest::Client::new(), "/tmp".into());
        assert!(skins.cached("../x").is_err());
    }
}
