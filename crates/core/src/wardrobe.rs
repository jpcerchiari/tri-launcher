//! Skins guardadas no computador, para trocar com um clique.

use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use base64::{Engine, prelude::BASE64_STANDARD};
use image::ImageFormat;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::{Error, Result, error::IoContext, files, paths::safe_join};

const MAX_BYTES: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outfit {
    pub id: String,
    pub name: String,
    /// Modelo de braços finos.
    pub slim: bool,
    added: u64,
    /// Imagem em `data:`, só para a interface.
    #[serde(default, skip_deserializing, skip_serializing_if = "String::is_empty")]
    pub image: String,
}

#[derive(Clone)]
pub struct Wardrobe {
    dir: PathBuf,
}

impl Wardrobe {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn index(&self) -> PathBuf {
        self.dir.join("skins.json")
    }

    fn file(&self, id: &str) -> Result<PathBuf> {
        safe_join(&self.dir, &format!("{id}.png"))
    }

    fn read(&self) -> Result<Vec<Outfit>> {
        files::read_or_default(&self.index())
    }

    /// As guardadas por último vêm primeiro.
    pub fn list(&self) -> Result<Vec<Outfit>> {
        let mut all = self.read()?;
        all.retain_mut(|outfit| match self.png(&outfit.id) {
            Ok(png) => {
                outfit.image = data_url(&png);
                true
            }
            Err(_) => false,
        });
        all.sort_by_key(|outfit| std::cmp::Reverse(outfit.added));
        Ok(all)
    }

    pub fn png(&self, id: &str) -> Result<Vec<u8>> {
        let path = self.file(id)?;
        fs::read(&path).at(&path)
    }

    pub fn get(&self, id: &str) -> Result<Outfit> {
        let found = self.read()?.into_iter().find(|outfit| outfit.id == id);
        found.ok_or(Error::BadSkin)
    }

    /// Guarda uma skin. Sem `slim`, descobre o modelo pela imagem. Uma skin
    /// repetida só volta para o começo.
    pub fn add(&self, png: &[u8], name: &str, slim: Option<bool>) -> Result<String> {
        let (id, detected) = inspect(png)?;
        let mut all = self.read()?;
        let old = all.iter().position(|outfit| outfit.id == id);
        let old = old.map(|index| all.remove(index));
        let name: String = name.trim().chars().take(40).collect();
        let millis = SystemTime::now().duration_since(UNIX_EPOCH);
        all.push(Outfit {
            slim: slim
                .or(old.as_ref().map(|outfit| outfit.slim))
                .unwrap_or(detected),
            name: match old {
                Some(outfit) => outfit.name,
                None if name.is_empty() => "Skin".to_owned(),
                None => name,
            },
            added: millis.map_or(0, |time| time.as_millis() as u64),
            image: String::new(),
            id: id.clone(),
        });
        files::write(&self.file(&id)?, png)?;
        files::write_json(&self.index(), &all)?;
        Ok(id)
    }

    /// Guarda uma skin que veio como `data:`.
    pub fn add_data(&self, image: &str, name: &str, slim: bool) -> Result<String> {
        let png = image
            .split_once(";base64,")
            .and_then(|(_, base64)| BASE64_STANDARD.decode(base64).ok())
            .ok_or(Error::BadSkin)?;
        self.add(&png, name, Some(slim))
    }

    pub fn set_slim(&self, id: &str, slim: bool) -> Result<()> {
        let mut all = self.read()?;
        for outfit in all.iter_mut().filter(|outfit| outfit.id == id) {
            outfit.slim = slim;
        }
        files::write_json(&self.index(), &all)
    }

    /// Tira do guarda-roupa; a imagem vai para a lixeira do sistema.
    pub fn remove(&self, id: &str) -> Result<()> {
        let mut all = self.read()?;
        all.retain(|outfit| outfit.id != id);
        let file = self.file(id)?;
        if file.exists() {
            trash::delete(&file).map_err(|e| Error::Trash(e.to_string()))?;
        }
        files::write_json(&self.index(), &all)
    }
}

pub fn data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", BASE64_STANDARD.encode(png))
}

/// Confere o formato que o jogo aceita. Devolve a identidade da skin, que vem dos
/// pixels porque o servidor recodifica o PNG, e se os braços são finos.
pub fn inspect(png: &[u8]) -> Result<(String, bool)> {
    if png.len() > MAX_BYTES {
        return Err(Error::BadSkin);
    }
    let image =
        image::load_from_memory_with_format(png, ImageFormat::Png).map_err(|_| Error::BadSkin)?;
    let image = image.into_rgba8();
    let slim = match image.dimensions() {
        // Os braços finos deixam vazia a última coluna de trás do braço.
        (64, 64) => (20..32).all(|y| image.get_pixel(54, y).0[3] == 0),
        (64, 32) => false,
        _ => return Err(Error::BadSkin),
    };
    let mut hash = Sha1::new();
    for pixel in image.pixels() {
        // A cor de um pixel invisível não importa.
        hash.update(if pixel.0[3] == 0 { [0; 4] } else { pixel.0 });
    }
    let id = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok((id, slim))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, Rgba, RgbaImage};

    fn png(width: u32, height: u32, arm: u8) -> Vec<u8> {
        let mut image = RgbaImage::from_pixel(width, height, Rgba([200, 100, 50, 255]));
        if height == 64 {
            for y in 20..32 {
                for x in 54..56 {
                    image.put_pixel(x, y, Rgba([0, 0, 0, arm]));
                }
            }
        }
        let mut out = std::io::Cursor::new(Vec::new());
        DynamicImage::from(image)
            .write_to(&mut out, ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn keeps_skins_and_guesses_their_model() {
        let dir = tempfile::tempdir().unwrap();
        let wardrobe = Wardrobe::new(dir.path().join("w"));
        let classic = wardrobe.add(&png(64, 64, 255), "Clássica", None).unwrap();
        let slim = wardrobe.add(&png(64, 64, 0), " ", None).unwrap();
        assert!(!wardrobe.get(&classic).unwrap().slim);
        assert!(wardrobe.get(&slim).unwrap().slim);
        assert_eq!(wardrobe.get(&slim).unwrap().name, "Skin");

        wardrobe.set_slim(&classic, true).unwrap();
        let image = data_url(&png(64, 64, 255));
        std::thread::sleep(std::time::Duration::from_millis(2));
        wardrobe.add(&png(64, 64, 255), "Outro nome", None).unwrap();
        let all = wardrobe.list().unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].name.as_str(), all[0].slim), ("Clássica", true));
        assert_eq!(all[0].image, image);
        let saved = fs::read_to_string(wardrobe.index()).unwrap();
        assert!(!saved.contains("data:image"));

        assert_eq!(
            wardrobe.add_data(&image, "x", false).unwrap(),
            classic,
            "a mesma imagem é a mesma skin"
        );
        for bad in [png(128, 128, 255), b"nada".to_vec()] {
            assert!(matches!(wardrobe.add(&bad, "x", None), Err(Error::BadSkin)));
        }
        assert!(wardrobe.png("../x").is_err());
    }
}
