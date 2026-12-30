//! Baixa tudo que uma versão do Minecraft precisa para abrir.

use std::{
    collections::HashSet,
    fs::File,
    path::{Path, PathBuf},
};

use tokio::fs;

use crate::{
    Error, Result,
    download::{Check, Downloader, Job, Progress},
    error::IoContext,
    files,
    loaders::{self, Loader},
    paths::{Paths, safe_join},
    runtime,
    version::{AssetIndex, MANIFEST_URL, Manifest, ManifestEntry, RemoteFile, Version, allowed},
};

const ASSETS_URL: &str = "https://resources.download.minecraft.net";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Java,
    Game,
    Loader,
    Assets,
}

/// Uma versão pronta para abrir.
#[derive(Debug, Clone)]
pub struct Installed {
    /// Versão do Minecraft; com um loader, `version.id` é outro nome.
    pub minecraft: String,
    pub version: Version,
    pub java: PathBuf,
    pub classpath: Vec<PathBuf>,
    pub natives: PathBuf,
    pub assets_index: String,
    /// Pasta com nomes legíveis, usada só por versões antigas.
    pub legacy_assets: Option<PathBuf>,
    pub map_to_resources: bool,
    pub log_config: Option<PathBuf>,
}

impl Installed {
    pub fn client_jar(&self) -> &Path {
        self.classpath
            .last()
            .expect("o jogo é sempre o último item")
    }
}

/// Lista de versões. Sem internet, usa a última lista baixada.
pub async fn manifest(downloader: &Downloader, paths: &Paths) -> Result<Manifest> {
    let cache = paths.root.join("versions/manifest.json");
    let saved = std::fs::read(&cache)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let fresh = match saved {
        // Quem está sem internet não espera as novas tentativas.
        Some(saved) => match downloader.fresh_json::<Manifest>(MANIFEST_URL).await {
            Ok(fresh) => fresh,
            Err(_) => return Ok(saved),
        },
        None => downloader.json(MANIFEST_URL).await?,
    };
    files::write_json(&cache, &fresh)?;
    Ok(fresh)
}

pub async fn install(
    downloader: &Downloader,
    paths: &Paths,
    entry: &ManifestEntry,
    loader: Option<&Loader>,
    check: Check,
    on_progress: &(dyn Fn(Stage, Progress) + Sync),
) -> Result<Installed> {
    let version_dir = paths.version_dir(&entry.id)?;
    let mut version: Version = downloader
        .json_file(
            &Job {
                url: entry.url.clone(),
                path: version_dir.join(format!("{}.json", entry.id)),
                sha1: Some(entry.sha1.clone()),
                size: None,
            },
            // A Mojang republica versões; o hash diz se a descrição mudou.
            Check::Hash,
        )
        .await?;
    let missing = |field| Error::IncompleteVersion {
        version: entry.id.clone(),
        field,
    };

    let component = version
        .java_version
        .as_ref()
        .map_or("jre-legacy", |java| java.component.as_str());
    let java = runtime::ensure(downloader, paths, component, check, &|p| {
        on_progress(Stage::Java, p);
    })
    .await?;

    let client = &version
        .downloads
        .as_ref()
        .ok_or_else(|| missing("o jogo"))?
        .client;
    let mut client_path = version_dir.join(format!("{}.jar", entry.id));
    downloader
        .all(&[job(client, client_path.clone())], check, &|p| {
            on_progress(Stage::Game, p);
        })
        .await?;
    if let Some(loader) = loader {
        on_progress(Stage::Loader, Progress::default());
        let context = loaders::Context {
            downloader,
            paths,
            java: &java,
            client_jar: &client_path,
            minecraft: &entry.id,
            check,
        };
        let overlay = loaders::prepare(&context, loader).await?;
        let id = loaders::version_id(loader, &entry.id);
        // O Forge exige que o jar do jogo tenha o nome da versão aberta.
        let link = paths.version_dir(&id)?.join(format!("{id}.jar"));
        link_or_copy(&client_path, &link)?;
        client_path = link;
        overlay.apply(&mut version, id);
    }

    let mut jobs = Vec::new();
    let mut classpath = Vec::new();
    let mut native_jars = Vec::new();
    for library in version.libraries.iter().filter(|l| allowed(&l.rules, &[])) {
        if let Some(path) = loaders::library_path(library, &paths.libraries())?
            && !classpath.contains(&path)
        {
            jobs.extend(loaders::library_job(library, &paths.libraries())?);
            classpath.push(path);
        }
        if let Some(file) = library.native() {
            let path = safe_join(&paths.libraries(), &file.path)?;
            if !native_jars.contains(&path) {
                jobs.push(job(&file.file, path.clone()));
                native_jars.push(path);
            }
        }
    }
    classpath.push(client_path);

    let mut log_config = None;
    if let Some(client) = version.logging.as_ref().and_then(|l| l.client.as_ref()) {
        let path = safe_join(&paths.assets().join("log_configs"), &client.file.id)?;
        jobs.push(job(&client.file.file, path.clone()));
        log_config = Some(path);
    }
    downloader
        .all(&jobs, check, &|p| on_progress(Stage::Game, p))
        .await?;

    let natives = version_dir.join("natives");
    fs::create_dir_all(&natives).await.at(&natives)?;
    let target = natives.clone();
    blocking(move || {
        native_jars
            .iter()
            .try_for_each(|jar| extract_natives(jar, &target))
    })
    .await?;

    let index_ref = version
        .asset_index
        .as_ref()
        .ok_or_else(|| missing("os assets"))?;
    let index: AssetIndex = downloader
        .json_file(
            &job(
                &index_ref.file,
                safe_join(
                    &paths.assets().join("indexes"),
                    &format!("{}.json", index_ref.id),
                )?,
            ),
            Check::Hash,
        )
        .await?;
    let objects = paths.assets().join("objects");
    let mut seen = HashSet::new();
    let mut jobs = Vec::new();
    for object in index.objects.values() {
        if seen.insert(&object.hash) {
            let name = object_name(&object.hash)?;
            jobs.push(Job {
                url: format!("{ASSETS_URL}/{name}"),
                path: objects.join(&name),
                sha1: Some(object.hash.clone()),
                size: Some(object.size),
            });
        }
    }
    downloader
        .all(&jobs, check, &|p| on_progress(Stage::Assets, p))
        .await?;

    let assets_index = index_ref.id.clone();
    let mut legacy_assets = None;
    let map_to_resources = index.map_to_resources;
    if index.is_virtual || map_to_resources {
        let dir = safe_join(&paths.assets().join("virtual"), &assets_index)?;
        legacy_assets = Some(dir.clone());
        blocking(move || link_legacy_assets(&index, &objects, &dir)).await?;
    }

    Ok(Installed {
        minecraft: entry.id.clone(),
        java,
        classpath,
        natives,
        assets_index,
        legacy_assets,
        map_to_resources,
        log_config,
        version,
    })
}

fn job(file: &RemoteFile, path: PathBuf) -> Job {
    Job {
        url: file.url.clone(),
        path,
        sha1: Some(file.sha1.clone()),
        size: Some(file.size),
    }
}

fn object_name(hash: &str) -> Result<String> {
    if hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(format!("{}/{hash}", &hash[..2]))
    } else {
        Err(Error::UnsafePath(hash.to_owned()))
    }
}

pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .expect("a tarefa de arquivos entrou em pânico")
}

fn extract_natives(jar: &Path, target: &Path) -> Result<()> {
    let zip_error = |source| Error::Zip {
        path: jar.to_owned(),
        source,
    };
    let mut archive = zip::ZipArchive::new(File::open(jar).at(jar)?).map_err(zip_error)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(zip_error)?;
        // Só as bibliotecas interessam, e o jogo as procura na raiz da pasta.
        let Some(name) = entry
            .enclosed_name()
            .filter(|path| path.extension().is_some_and(|ext| ext == "so"))
            .and_then(|path| path.file_name().map(ToOwned::to_owned))
        else {
            continue;
        };
        let path = target.join(name);
        if path.metadata().is_ok_and(|meta| meta.len() == entry.size()) {
            continue;
        }
        let mut file = File::create(&path).at(&path)?;
        std::io::copy(&mut entry, &mut file).at(&path)?;
    }
    Ok(())
}

fn link_legacy_assets(index: &AssetIndex, objects: &Path, dir: &Path) -> Result<()> {
    for (name, object) in &index.objects {
        let source = objects.join(object_name(&object.hash)?);
        link_or_copy(&source, &safe_join(dir, name)?)?;
    }
    Ok(())
}

/// Usa um hardlink para não ocupar espaço de novo; copia se for outro disco.
pub(crate) fn link_or_copy(source: &Path, target: &Path) -> Result<()> {
    if target.exists() {
        return Ok(());
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).at(parent)?;
    }
    if std::fs::hard_link(source, target).is_err() {
        std::fs::copy(source, target).at(target)?;
    }
    Ok(())
}
