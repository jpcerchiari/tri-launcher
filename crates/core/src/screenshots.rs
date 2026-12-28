//! Prints de todas as instâncias e o fundo que cada uma pode ter.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use image::{DynamicImage, ImageFormat, codecs::jpeg::JpegEncoder, imageops::FilterType};
use serde::Serialize;
use sha1::{Digest, Sha1};

use crate::{
    Error, Result,
    error::IoContext,
    files,
    instances::Instances,
    paths::{Paths, safe_join},
};

/// Lados máximos das imagens geradas.
const THUMB: (u32, u32) = (480, 480);
const BACKGROUND: (u32, u32) = (1920, 1200);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shot {
    pub instance: String,
    pub file: String,
    /// Quando foi tirado, em segundos.
    pub taken: u64,
}

/// Todos os prints, os mais novos primeiro.
pub fn list(instances: &Instances) -> Result<Vec<Shot>> {
    let mut all = Vec::new();
    for instance in instances.list()? {
        let dir = instances.game_dir(&instance.id)?.join("screenshots");
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(file) = entry.file_name().into_string() else {
                continue;
            };
            let Ok(data) = entry.metadata() else { continue };
            if data.is_file() && is_shot(&file) {
                all.push(Shot {
                    instance: instance.id.clone(),
                    file,
                    taken: seconds(data.modified().ok()),
                });
            }
        }
    }
    all.sort_by(|a, b| b.taken.cmp(&a.taken).then_with(|| b.file.cmp(&a.file)));
    Ok(all)
}

fn is_shot(file: &str) -> bool {
    file.ends_with(".png") && !file.contains('/')
}

fn seconds(time: Option<SystemTime>) -> u64 {
    time.and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |time| time.as_secs())
}

/// Caminho de um print, que nunca sai da pasta deles.
pub fn path(instances: &Instances, id: &str, file: &str) -> Result<PathBuf> {
    if !is_shot(file) {
        return Err(Error::UnsafePath(file.to_owned()));
    }
    safe_join(&instances.game_dir(id)?.join("screenshots"), file)
}

/// Miniatura de um print, criada na primeira vez.
pub fn thumb(paths: &Paths, instances: &Instances, id: &str, file: &str) -> Result<PathBuf> {
    let source = path(instances, id, file)?;
    let thumb = thumb_path(paths, &source)?;
    if !thumb.exists() {
        save(&open(&source)?.thumbnail(THUMB.0, THUMB.1), &thumb)?;
    }
    Ok(thumb)
}

fn thumb_path(paths: &Paths, source: &Path) -> Result<PathBuf> {
    let data = source.metadata().at(source)?;
    let mut hash = Sha1::new();
    hash.update(source.as_os_str().as_encoded_bytes());
    hash.update(seconds(data.modified().ok()).to_le_bytes());
    hash.update(data.len().to_le_bytes());
    let name: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(paths.root.join("thumbs").join(format!("{name}.jpg")))
}

/// Move o print para a lixeira do sistema.
pub fn delete(paths: &Paths, instances: &Instances, id: &str, file: &str) -> Result<()> {
    let source = path(instances, id, file)?;
    let thumb = thumb_path(paths, &source)?;
    trash::delete(&source).map_err(|e| Error::Trash(e.to_string()))?;
    let _ = fs::remove_file(thumb);
    Ok(())
}

/// Usa o print como fundo da instância. É uma cópia: apagar o print não a
/// afeta.
pub fn set_background(instances: &Instances, id: &str, file: &str) -> Result<()> {
    let mut instance = instances.get(id)?;
    let image = open(&path(instances, id, file)?)?;
    let large = if image.width() > BACKGROUND.0 || image.height() > BACKGROUND.1 {
        image.resize(BACKGROUND.0, BACKGROUND.1, FilterType::Triangle)
    } else {
        image
    };
    let dir = instances.dir(id)?;
    save(&large.thumbnail(THUMB.0, THUMB.1), &background(&dir, true))?;
    save(&large, &background(&dir, false))?;
    instance.background = Some(seconds(Some(SystemTime::now())));
    instances.save(&instance)
}

pub fn clear_background(instances: &Instances, id: &str) -> Result<()> {
    let mut instance = instances.get(id)?;
    instance.background = None;
    instances.save(&instance)?;
    let dir = instances.dir(id)?;
    for small in [true, false] {
        let _ = fs::remove_file(background(&dir, small));
    }
    Ok(())
}

pub fn background(dir: &Path, small: bool) -> PathBuf {
    dir.join(if small {
        "background-small.jpg"
    } else {
        "background.jpg"
    })
}

fn open(path: &Path) -> Result<DynamicImage> {
    let bytes = fs::read(path).at(path)?;
    image::load_from_memory_with_format(&bytes, ImageFormat::Png).map_err(|_| Error::BadImage)
}

fn save(image: &DynamicImage, path: &Path) -> Result<()> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, 88)
        .encode_image(&image.to_rgb8())
        .map_err(|_| Error::BadImage)?;
    files::write(path, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::GameConfig;

    #[test]
    fn makes_thumbs_and_backgrounds_from_shots() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        let instances = Instances::new(dir.path().join("instances"));
        let id = instances
            .create("A", "1.21.1", None, &GameConfig::default())
            .unwrap()
            .id;
        let folder = instances.game_dir(&id).unwrap().join("screenshots");
        fs::create_dir_all(folder.join("pasta.png")).unwrap();
        fs::write(folder.join("nota.txt"), "x").unwrap();
        fs::write(folder.join("ruim.png"), "x").unwrap();
        DynamicImage::new_rgba8(2560, 1440)
            .save(folder.join("a.png"))
            .unwrap();

        let shots = list(&instances).unwrap();
        assert_eq!(shots.len(), 2);
        assert!(shots.iter().any(|shot| shot.file == "a.png"));
        let small = thumb(&paths, &instances, &id, "a.png").unwrap();
        assert_eq!(image::image_dimensions(&small).unwrap(), (480, 270));
        assert!(thumb(&paths, &instances, &id, "ruim.png").is_err());
        assert!(path(&instances, &id, "../options.png").is_err());

        set_background(&instances, &id, "a.png").unwrap();
        let home = instances.dir(&id).unwrap();
        let large = background(&home, false);
        assert_eq!(image::image_dimensions(&large).unwrap(), (1920, 1080));
        let copy = instances.duplicate(&id).unwrap();
        assert!(copy.background.is_some());
        assert!(background(&instances.dir(&copy.id).unwrap(), true).exists());
        clear_background(&instances, &id).unwrap();
        assert!(!large.exists() && instances.get(&id).unwrap().background.is_none());
    }
}
