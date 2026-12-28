//! Leitura e escrita dos arquivos JSON do launcher.

use std::{fs, io, io::Write, path::Path};

use serde::{Serialize, de::DeserializeOwned};

use crate::{Result, error::IoContext};

/// Um arquivo ausente resulta nos valores padrão; um arquivo inválido é
/// guardado como `.invalid` para não ser sobrescrito.
pub fn read_or_default<T: DeserializeOwned + Default>(path: &Path) -> Result<T> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        Err(e) => return Err(e).at(path),
    };
    match serde_json::from_slice(&bytes) {
        Ok(value) => Ok(value),
        Err(_) => {
            fs::rename(path, path.with_extension("json.invalid")).at(path)?;
            Ok(T::default())
        }
    }
}

pub fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let json = serde_json::to_vec_pretty(value).expect("os dados do launcher sempre viram JSON");
    write(path, &json)
}

/// Grava em um arquivo temporário e renomeia, para que uma queda no meio da
/// escrita nunca deixe o arquivo pela metade.
pub fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".tmp");
    let tmp = path.with_file_name(name);
    let write = || -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    };
    write().at(path)
}
