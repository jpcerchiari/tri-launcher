//! Troca de instâncias por arquivo, no formato `.mrpack` do Modrinth, que
//! outros launchers também abrem.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use serde::Serialize;
use serde_json::json;
use sha1::{Digest, Sha1};
use sha2::Sha512;
use zip::write::SimpleFileOptions;

use super::{Content, Item, Report, State};
use crate::{
    Error, Result,
    config::GameConfig,
    error::IoContext,
    install::blocking,
    instances::Instance,
    modrinth::{PACK_LOADERS, allowed_url},
};

/// Pastas cujos arquivos costumam estar no Modrinth.
pub(super) const CONTENT: [&str; 3] = ["mods", "resourcepacks", "shaderpacks"];
/// O que os mods e modpacks leem. Mundos, prints e servidores ficam de fora.
const CONFIGS: [&str; 7] = [
    "config",
    "defaultconfigs",
    "kubejs",
    "scripts",
    "resources",
    "global_packs",
    "options.txt",
];

/// O que foi para o arquivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Shared {
    /// Itens que o amigo baixa do Modrinth.
    pub linked: usize,
    /// Itens copiados para dentro do arquivo.
    pub copied: usize,
}

pub(super) struct LocalFile {
    pub path: String,
    pub sha1: String,
    sha512: String,
    pub size: u64,
}

impl Content {
    /// Grava a instância em um arquivo. Só entram cópias do que não está no
    /// Modrinth.
    pub async fn export(&self, id: &str, target: PathBuf, configs: bool) -> Result<Shared> {
        let instance = self.instances.get(id)?;
        let game_dir = self.instances.game_dir(id)?;
        let dir = game_dir.clone();
        let files = blocking(move || scan(&dir, &CONTENT)).await?;
        let hashes: Vec<String> = files.iter().map(|file| file.sha1.clone()).collect();
        let known = self.api.versions_of(&hashes).await?;

        let mut linked = Vec::new();
        let mut copied = Vec::new();
        for file in files {
            let url = known.get(&file.sha1).and_then(|version| {
                let same = |found: &&crate::modrinth::VersionFile| found.hashes.sha1 == file.sha1;
                Some(&version.files.iter().find(same)?.url)
            });
            match url.filter(|url| allowed_url(url)) {
                Some(url) => linked.push(json!({
                    "path": file.path,
                    "hashes": { "sha1": file.sha1, "sha512": file.sha512 },
                    "downloads": [url],
                    "fileSize": file.size,
                })),
                None => copied.push(file.path),
            }
        }
        let shared = Shared {
            linked: linked.len(),
            copied: copied.len(),
        };
        let index = index(&instance, &linked);
        blocking(move || {
            if configs {
                for name in CONFIGS {
                    walk(&game_dir, name, &mut copied)?;
                }
            }
            write_pack(&target, &game_dir, &index, &copied)
        })
        .await?;
        Ok(shared)
    }

    /// Completa os itens que estão no Modrinth, para poderem ser atualizados.
    pub(super) async fn identify(&self, items: &mut [Item]) -> Result<()> {
        let hashes: Vec<String> = items.iter().map(|item| item.sha1.clone()).collect();
        let versions = self.api.versions_of(&hashes).await?;
        let details = self.api.details(&hashes).await?;
        for item in items {
            let (Some(version), Some(project)) =
                (versions.get(&item.sha1), details.get(&item.sha1))
            else {
                continue;
            };
            item.from_pack = false;
            item.title.clone_from(&project.title);
            item.project = Some(version.project_id.clone());
            item.version = Some(version.id.clone());
            item.version_number.clone_from(&version.version_number);
        }
        Ok(())
    }

    /// Cria uma instância com o que veio em um `.mrpack`.
    pub async fn import(
        &self,
        archive: PathBuf,
        config: &GameConfig,
        report: Report<'_>,
    ) -> Result<Instance> {
        let (name, target, mut items) = self.fetch(&archive, report).await?;
        self.identify(&mut items).await?;
        let name = match name.trim() {
            "" => target.minecraft.clone(),
            name => name.chars().take(80).collect(),
        };
        let instance = self
            .instances
            .create(&name, &target.minecraft, target.loader, config)?;
        let state = State { pack: None, items };
        self.fill(&instance, state, Some(archive)).await?;
        self.instances.get(&instance.id)
    }
}

fn index(instance: &Instance, files: &[serde_json::Value]) -> Vec<u8> {
    let mut dependencies = json!({ "minecraft": instance.version });
    if let Some(loader) = &instance.loader
        && let Some((name, _)) = PACK_LOADERS.iter().find(|(_, kind)| *kind == loader.kind)
    {
        dependencies[*name] = json!(loader.version);
    }
    let index = json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": "1",
        "name": instance.name,
        "files": files,
        "dependencies": dependencies,
    });
    serde_json::to_vec_pretty(&index).expect("o índice sempre vira JSON")
}

/// Arquivos das pastas pedidas, em uma ordem fixa.
pub(super) fn scan(game_dir: &Path, folders: &[&str]) -> Result<Vec<LocalFile>> {
    let mut paths = Vec::new();
    for folder in folders {
        walk(game_dir, folder, &mut paths)?;
    }
    paths
        .into_iter()
        .map(|path| {
            let full = game_dir.join(&path);
            let bytes = fs::read(&full).at(&full)?;
            let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect();
            Ok(LocalFile {
                sha1: hex(&Sha1::digest(&bytes)),
                sha512: hex(&Sha512::digest(&bytes)),
                size: bytes.len() as u64,
                path,
            })
        })
        .collect()
}

/// Arquivos de uma pasta, ou o próprio arquivo, com caminhos relativos ao
/// jogo. Links simbólicos ficam de fora, porque podem sair da instância.
pub(super) fn walk(game_dir: &Path, path: &str, found: &mut Vec<String>) -> Result<()> {
    let full = game_dir.join(path);
    let Ok(kind) = fs::symlink_metadata(&full).map(|data| data.file_type()) else {
        return Ok(());
    };
    if kind.is_file() && !path.ends_with(".bak") {
        found.push(path.to_owned());
    } else if kind.is_dir() {
        let mut names: Vec<_> = fs::read_dir(&full)
            .at(&full)?
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| !name.starts_with('.'))
            .collect();
        names.sort();
        for name in names {
            walk(game_dir, &format!("{path}/{name}"), found)?;
        }
    }
    Ok(())
}

fn write_pack(target: &Path, game_dir: &Path, index: &[u8], copied: &[String]) -> Result<()> {
    // Um nome temporário evita deixar um arquivo pela metade.
    let temporary = target.with_extension("mrpack.tmp");
    let write = || -> Result<()> {
        let zip_error = |source| Error::Zip {
            path: target.to_owned(),
            source,
        };
        let file = fs::File::create(&temporary).at(target)?;
        let mut zip = zip::ZipWriter::new(io::BufWriter::new(file));
        let options = SimpleFileOptions::default();
        zip.start_file("modrinth.index.json", options)
            .map_err(zip_error)?;
        zip.write_all(index).at(target)?;
        for path in copied {
            let full = game_dir.join(path);
            zip.start_file(format!("overrides/{path}"), options)
                .map_err(zip_error)?;
            if path == "options.txt" {
                zip.write_all(&without_server(&fs::read(&full).at(&full)?))
                    .at(target)?;
            } else {
                let mut file = fs::File::open(&full).at(&full)?;
                io::copy(&mut file, &mut zip).at(target)?;
            }
        }
        zip.finish().map_err(zip_error)?.flush().at(target)?;
        fs::rename(&temporary, target).at(target)
    };
    write().inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

/// O jogo guarda nas opções o endereço do último servidor, que é particular.
fn without_server(options: &[u8]) -> Vec<u8> {
    options
        .split_inclusive(|byte| *byte == b'\n')
        .filter(|line| !line.starts_with(b"lastServer:"))
        .flatten()
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        content::{read_index, read_overrides},
        files,
        loaders::{Kind, Loader},
    };

    #[test]
    fn writes_a_pack_without_private_files() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("jogo");
        for (path, text) in [
            ("mods/a.jar", "a"),
            ("mods/sub/b.jar", "b"),
            ("mods/.index/a.toml", "x"),
            ("config/a.toml", "config"),
            (
                "options.txt",
                "fov:1\nlastServer:casa.exemplo\nlang:pt_br\n",
            ),
            ("options.txt.bak", "x"),
            ("saves/m/level.dat", "mundo"),
            ("servers.dat", "x"),
        ] {
            files::write(&game.join(path), text.as_bytes()).unwrap();
        }
        std::os::unix::fs::symlink(dir.path(), game.join("config/fora")).unwrap();
        let found = scan(&game, &CONTENT).unwrap();
        let paths: Vec<_> = found.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, ["mods/a.jar", "mods/sub/b.jar"]);
        assert_eq!(found[0].sha1, "86f7e437faa5a7fce15d1ddcb9eaeaea377667b8");

        let mut copied = vec!["mods/a.jar".to_owned()];
        for name in CONFIGS {
            walk(&game, name, &mut copied).unwrap();
        }
        let instance = Instance {
            id: "a".into(),
            name: "Do João".into(),
            version: "1.21.1".into(),
            loader: Some(Loader {
                kind: Kind::Quilt,
                version: "0.30".into(),
            }),
            memory_mb: None,
            jvm_args: Vec::new(),
            last_played: None,
            played: 0,
            background: None,
            biome: None,
            performance: None,
            origin: None,
            follows: false,
            new: false,
        };
        let target = dir.path().join("a.mrpack");
        write_pack(&target, &game, &index(&instance, &[]), &copied).unwrap();
        let read = read_index(&target).unwrap();
        assert_eq!(read.name, "Do João");
        let pack = read.target().unwrap();
        assert_eq!(
            (pack.minecraft, pack.loader),
            ("1.21.1".into(), instance.loader)
        );
        let mut inside = read_overrides(&target, false).unwrap();
        inside.sort();
        let inside: Vec<_> = inside
            .iter()
            .map(|(path, bytes)| (path.as_str(), std::str::from_utf8(bytes).unwrap()))
            .collect();
        assert_eq!(
            inside,
            [
                ("config/a.toml", "config"),
                ("mods/a.jar", "a"),
                ("options.txt", "fov:1\nlang:pt_br\n"),
            ]
        );
        assert!(!dir.path().join("a.mrpack.tmp").exists());
    }
}
