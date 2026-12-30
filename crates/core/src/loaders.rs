//! Fabric, Quilt, NeoForge e Forge: versões disponíveis e instalação.
//!
//! Cada loader é uma camada sobre o Minecraft original. Fabric e Quilt
//! publicam a camada pronta; NeoForge e Forge trazem um instalador com passos
//! ("processors") que geram arquivos a partir do jogo.

use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    process::Stdio,
};

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use tokio::{fs, process::Command};

use crate::{
    Error, Result,
    download::{Check, Downloader, Job, sha1_of},
    error::IoContext,
    files, outside,
    paths::{Paths, safe_join},
    version::{Arguments, Library, Version},
};

const FABRIC: &str = "https://meta.fabricmc.net/v2/versions/loader";
const QUILT: &str = "https://meta.quiltmc.org/v3/versions/loader";
const NEOFORGE_API: &str = "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged";
const NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases/net/neoforged";
const FORGE_MAVEN: &str = "https://maven.minecraftforge.net";
const FORGE_PROMOTIONS: &str =
    "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
const MOJANG_MAVEN: &str = "https://libraries.minecraft.net/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Fabric,
    Quilt,
    NeoForge,
    Forge,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fabric => "fabric",
            Self::Quilt => "quilt",
            Self::NeoForge => "neoforge",
            Self::Forge => "forge",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Fabric => "Fabric",
            Self::Quilt => "Quilt",
            Self::NeoForge => "NeoForge",
            Self::Forge => "Forge",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loader {
    pub kind: Kind,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LoaderVersion {
    pub version: String,
    pub stable: bool,
}

/// Versões do loader para um Minecraft, da mais nova para a mais antiga. A
/// lista vazia indica que o loader ainda não existe para ele.
pub async fn versions(
    downloader: &Downloader,
    kind: Kind,
    minecraft: &str,
) -> Result<Vec<LoaderVersion>> {
    let mut found: Vec<LoaderVersion> = match kind {
        Kind::Fabric | Kind::Quilt => {
            #[derive(Deserialize)]
            struct Entry {
                loader: Info,
            }
            #[derive(Deserialize)]
            struct Info {
                version: String,
                stable: Option<bool>,
            }
            let base = if kind == Kind::Fabric { FABRIC } else { QUILT };
            let entries: Vec<Entry> = match downloader.json(&format!("{base}/{minecraft}")).await {
                Ok(entries) => entries,
                Err(Error::Http(e))
                    if matches!(
                        e.status(),
                        Some(StatusCode::NOT_FOUND | StatusCode::BAD_REQUEST)
                    ) =>
                {
                    Vec::new()
                }
                Err(e) => return Err(e),
            };
            entries
                .into_iter()
                .map(|entry| LoaderVersion {
                    stable: entry
                        .loader
                        .stable
                        .unwrap_or(!entry.loader.version.contains('-')),
                    version: entry.loader.version,
                })
                .collect()
        }
        Kind::NeoForge => {
            #[derive(Deserialize)]
            struct List {
                versions: Vec<String>,
            }
            let (artifact, prefix) = neoforge_line(minecraft);
            let list: List = downloader
                .json(&format!("{NEOFORGE_API}/{artifact}"))
                .await?;
            list.versions
                .iter()
                .filter_map(|version| {
                    let rest = version.strip_prefix(&prefix)?;
                    // Na 1.20.1, a versão é o que vem depois do Minecraft.
                    let version = if artifact == "forge" { rest } else { version };
                    Some(LoaderVersion {
                        version: version.to_owned(),
                        stable: !version.contains('-'),
                    })
                })
                .collect()
        }
        Kind::Forge => {
            #[derive(Deserialize)]
            struct Promotions {
                promos: HashMap<String, String>,
            }
            let metadata = downloader
                .text(&format!(
                    "{FORGE_MAVEN}/net/minecraftforge/forge/maven-metadata.xml"
                ))
                .await?;
            let promotions: Promotions = downloader.json(FORGE_PROMOTIONS).await?;
            let recommended = promotions.promos.get(&format!("{minecraft}-recommended"));
            let prefix = format!("{minecraft}-");
            metadata
                .split("<version>")
                .skip(1)
                .filter_map(|part| part.split("</version>").next()?.strip_prefix(&prefix))
                .map(|version| LoaderVersion {
                    version: version.to_owned(),
                    stable: recommended.is_some_and(|r| version.split('-').next() == Some(r)),
                })
                .collect()
        }
    };
    // Nem todos os serviços devolvem a lista em ordem.
    found.sort_by_cached_key(|entry| std::cmp::Reverse((numbers(&entry.version), entry.stable)));
    Ok(found)
}

/// O NeoForge tira o "1." do Minecraft (1.21.1 vira 21.1.x) e, no formato novo,
/// sempre usa três números (26.4 vira 26.4.0.x). Na 1.20.1, era outro pacote.
fn neoforge_line(minecraft: &str) -> (&'static str, String) {
    if minecraft == "1.20.1" {
        return ("forge", "1.20.1-".to_owned());
    }
    let parts: Vec<&str> = minecraft.split('.').collect();
    let line = match parts.as_slice() {
        ["1", minor] => format!("{minor}.0."),
        ["1", minor, patch] => format!("{minor}.{patch}."),
        [year, drop] => format!("{year}.{drop}.0."),
        _ => format!("{minecraft}."),
    };
    ("neoforge", line)
}

fn numbers(version: &str) -> Vec<u32> {
    version
        .split(['.', '-', '+'])
        .map_while(|part| part.parse().ok())
        .collect()
}

/// O que o loader acrescenta ao Minecraft original.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overlay {
    main_class: String,
    #[serde(default)]
    arguments: Option<Arguments>,
    #[serde(default)]
    minecraft_arguments: Option<String>,
    libraries: Vec<Library>,
}

impl Overlay {
    pub(crate) fn libraries(&self) -> &[Library] {
        &self.libraries
    }

    pub fn apply(self, base: &mut Version, id: String) {
        base.id = id;
        base.main_class = self.main_class;
        if self.minecraft_arguments.is_some() {
            base.minecraft_arguments = self.minecraft_arguments;
        }
        if let Some(extra) = self.arguments {
            let arguments = base.arguments.get_or_insert_default();
            arguments.game.extend(extra.game);
            arguments.jvm.extend(extra.jvm);
        }
        // Duas versões da mesma biblioteca no classpath quebram o loader; a
        // dele vence, e vem antes.
        let mut libraries = self.libraries;
        let replaced: Vec<_> = libraries.iter().map(|l| identity(&l.name)).collect();
        libraries.extend(
            std::mem::take(&mut base.libraries)
                .into_iter()
                .filter(|l| !replaced.contains(&identity(&l.name))),
        );
        base.libraries = libraries;
    }
}

/// Coordenada sem a versão: `grupo:artefato:classificador`.
fn identity(name: &str) -> (String, String, String) {
    let mut parts = name.split('@').next().unwrap_or_default().split(':');
    let mut next = || parts.next().unwrap_or_default().to_owned();
    let (group, artifact, _version, classifier) = (next(), next(), next(), next());
    (group, artifact, classifier)
}

/// Converte `grupo:artefato:versão[:classificador][@extensão]` em caminho.
pub fn maven_path(name: &str) -> Result<String> {
    let (name, extension) = name.split_once('@').unwrap_or((name, "jar"));
    let parts: Vec<&str> = name.split(':').collect();
    let (group, artifact, version, suffix) = match parts.as_slice() {
        [group, artifact, version] => (group, artifact, version, String::new()),
        [group, artifact, version, classifier] => {
            (group, artifact, version, format!("-{classifier}"))
        }
        _ => return Err(Error::UnsafePath(name.to_owned())),
    };
    let group = group.replace('.', "/");
    Ok(format!(
        "{group}/{artifact}/{version}/{artifact}-{version}{suffix}.{extension}"
    ))
}

pub fn version_id(loader: &Loader, minecraft: &str) -> String {
    format!("{}-{}-{minecraft}", loader.kind.as_str(), loader.version)
}

pub(crate) struct Context<'a> {
    pub downloader: &'a Downloader,
    pub paths: &'a Paths,
    pub java: &'a Path,
    pub client_jar: &'a Path,
    pub minecraft: &'a str,
    pub check: Check,
}

/// Instala o loader, se faltar, e devolve a camada dele.
pub(crate) async fn prepare(context: &Context<'_>, loader: &Loader) -> Result<Overlay> {
    let dir = context
        .paths
        .version_dir(&version_id(loader, context.minecraft))?;
    // Gravado só no fim, então também indica que a instalação terminou.
    let done = dir.join("loader.json");
    if context.check == Check::Size
        && let Ok(bytes) = fs::read(&done).await
        && let Ok(overlay) = serde_json::from_slice(&bytes)
    {
        return Ok(overlay);
    }
    let Loader { kind, version } = loader;
    let minecraft = context.minecraft;
    let overlay = match kind {
        Kind::Fabric | Kind::Quilt => {
            let base = if *kind == Kind::Fabric { FABRIC } else { QUILT };
            let url = format!("{base}/{minecraft}/{version}/profile/json");
            context.downloader.json(&url).await?
        }
        Kind::NeoForge => {
            let (artifact, _) = neoforge_line(minecraft);
            let full = if artifact == "forge" {
                format!("{minecraft}-{version}")
            } else {
                version.clone()
            };
            let url = format!("{NEOFORGE_MAVEN}/{artifact}/{full}/{artifact}-{full}-installer.jar");
            run_installer(context, &dir, url).await?
        }
        Kind::Forge => {
            let full = format!("{minecraft}-{version}");
            let url =
                format!("{FORGE_MAVEN}/net/minecraftforge/forge/{full}/forge-{full}-installer.jar");
            run_installer(context, &dir, url).await?
        }
    };
    files::write_json(&done, &overlay)?;
    Ok(overlay)
}

#[derive(Deserialize)]
struct InstallProfile {
    json: String,
    #[serde(default)]
    data: HashMap<String, Sided>,
    #[serde(default)]
    processors: Vec<Processor>,
    #[serde(default)]
    libraries: Vec<Library>,
}

#[derive(Deserialize)]
struct Sided {
    client: String,
}

#[derive(Deserialize)]
struct Processor {
    sides: Option<Vec<String>>,
    jar: String,
    #[serde(default)]
    classpath: Vec<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    outputs: HashMap<String, String>,
}

/// Formato do Forge até a 1.12.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyProfile {
    install: LegacyInstall,
    version_info: Overlay,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyInstall {
    path: String,
    file_path: String,
}

async fn run_installer(context: &Context<'_>, dir: &Path, url: String) -> Result<Overlay> {
    let work = dir.join("instalador");
    let installer = work.join("installer.jar");
    let job = Job {
        url,
        path: installer.clone(),
        sha1: None,
        size: None,
    };
    context.downloader.all(&[job], Check::Size, &|_| {}).await?;
    let libraries = context.paths.libraries();

    let profile = read_entry(&installer, "install_profile.json")?;
    let overlay = if let Ok(legacy) = serde_json::from_slice::<LegacyProfile>(&profile) {
        let target = safe_join(&libraries, &maven_path(&legacy.install.path)?)?;
        files::write(&target, &read_entry(&installer, &legacy.install.file_path)?)?;
        let mut overlay = legacy.version_info;
        overlay.libraries.retain(|library| library.client_req);
        overlay
    } else {
        let profile: InstallProfile = parse("install_profile.json", &profile)?;
        let overlay = parse(
            &profile.json,
            &read_entry(&installer, profile.json.trim_start_matches('/'))?,
        )?;
        extract_maven(&installer, &libraries)?;
        run_processors(context, &work, &installer, &profile).await?;
        overlay
    };
    // Os dados temporários do instalador passam de 10 MB.
    fs::remove_dir_all(&work).await.at(&work)?;
    Ok(overlay)
}

async fn run_processors(
    context: &Context<'_>,
    work: &Path,
    installer: &Path,
    profile: &InstallProfile,
) -> Result<()> {
    let libraries = context.paths.libraries();
    let jobs = profile
        .libraries
        .iter()
        .filter_map(|library| library_job(library, &libraries).transpose())
        .collect::<Result<Vec<_>>>()?;
    context
        .downloader
        .all(&jobs, context.check, &|_| {})
        .await?;

    let text = |path: &Path| path.to_string_lossy().into_owned();
    let mut values = HashMap::from([
        ("SIDE".to_owned(), "client".to_owned()),
        ("MINECRAFT_JAR".to_owned(), text(context.client_jar)),
        ("MINECRAFT_VERSION".to_owned(), context.minecraft.to_owned()),
        ("ROOT".to_owned(), text(&context.paths.root)),
        ("INSTALLER".to_owned(), text(installer)),
        ("LIBRARY_DIR".to_owned(), text(&libraries)),
    ]);
    for (key, sided) in &profile.data {
        let value = if let Some(inner) = sided.client.strip_prefix('/') {
            let path = safe_join(work, inner)?;
            files::write(&path, &read_entry(installer, inner)?)?;
            text(&path)
        } else {
            literal(&sided.client, &libraries)?
        };
        values.insert(key.clone(), value);
    }

    for processor in &profile.processors {
        let for_client = processor
            .sides
            .as_ref()
            .is_none_or(|sides| sides.iter().any(|side| side == "client"));
        if for_client {
            run_processor(context, processor, &values, &libraries).await?;
        }
    }
    Ok(())
}

async fn run_processor(
    context: &Context<'_>,
    processor: &Processor,
    values: &HashMap<String, String>,
    libraries: &Path,
) -> Result<()> {
    let resolve = |arg: &str| literal(&fill(arg, values), libraries);
    let jar = safe_join(libraries, &maven_path(&processor.jar)?)?;
    let mut classpath = vec![jar.to_string_lossy().into_owned()];
    for name in &processor.classpath {
        let path = safe_join(libraries, &maven_path(name)?)?;
        classpath.push(path.to_string_lossy().into_owned());
    }
    let args = processor
        .args
        .iter()
        .map(|arg| resolve(arg))
        .collect::<Result<Vec<_>>>()?;

    let output = Command::from(outside::command(context.java))
        .arg("-cp")
        .arg(classpath.join(":"))
        .arg(main_class(&jar)?)
        .args(args)
        .current_dir(&context.paths.root)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .at(context.java)?;
    let failure = |details: String| Error::LoaderInstall {
        step: processor.jar.clone(),
        details,
    };
    if !output.status.success() {
        let log = [output.stdout, output.stderr].concat();
        let log = String::from_utf8_lossy(&log);
        let lines: Vec<&str> = log.trim().lines().collect();
        let tail = lines[lines.len().saturating_sub(5)..].join("\n");
        return Err(failure(tail));
    }
    for (path, sha1) in &processor.outputs {
        let path = PathBuf::from(resolve(path)?);
        if sha1_of(&path).await? != resolve(sha1)? {
            return Err(failure(format!(
                "{} não corresponde ao esperado",
                path.display()
            )));
        }
    }
    Ok(())
}

/// `[coordenada]` vira caminho de biblioteca; `'texto'` perde as aspas.
fn literal(value: &str, libraries: &Path) -> Result<String> {
    if let Some(name) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
        let path = safe_join(libraries, &maven_path(name)?)?;
        return Ok(path.to_string_lossy().into_owned());
    }
    Ok(value
        .strip_prefix('\'')
        .and_then(|v| v.strip_suffix('\''))
        .unwrap_or(value)
        .to_owned())
}

fn fill(template: &str, values: &HashMap<String, String>) -> String {
    let mut out = template.to_owned();
    for (key, value) in values {
        out = out.replace(&format!("{{{key}}}"), value);
    }
    out
}

/// Download de uma biblioteca, ou `None` se um instalador já a gerou.
pub(crate) fn library_job(library: &Library, libraries: &Path) -> Result<Option<Job>> {
    if let Some(artifact) = library.artifact() {
        if artifact.file.url.is_empty() {
            return Ok(None);
        }
        return Ok(Some(Job {
            url: artifact.file.url.clone(),
            path: safe_join(libraries, &artifact.path)?,
            sha1: Some(artifact.file.sha1.clone()),
            size: Some(artifact.file.size),
        }));
    }
    if library.downloads.is_some() || !library.natives.is_empty() {
        return Ok(None);
    }
    let path = maven_path(&library.name)?;
    let target = safe_join(libraries, &path)?;
    // O Forge antigo traz o próprio jar dentro do instalador.
    if library.sha1.is_none() && library.name.starts_with("net.minecraftforge:forge:") {
        return Ok(None);
    }
    let base = library
        .url
        .as_deref()
        .unwrap_or(MOJANG_MAVEN)
        .replace("http://files.minecraftforge.net/maven", FORGE_MAVEN)
        .replace("http://", "https://");
    Ok(Some(Job {
        url: format!("{}/{path}", base.trim_end_matches('/')),
        path: target,
        sha1: library.sha1.clone(),
        size: library.size,
    }))
}

/// Onde a biblioteca fica no disco, se ela entrar no classpath.
pub(crate) fn library_path(library: &Library, libraries: &Path) -> Result<Option<PathBuf>> {
    let path = match (library.artifact(), &library.downloads) {
        (Some(artifact), _) => artifact.path.clone(),
        (None, None) if library.natives.is_empty() => maven_path(&library.name)?,
        _ => return Ok(None),
    };
    safe_join(libraries, &path).map(Some)
}

fn parse<T: serde::de::DeserializeOwned>(origin: &str, bytes: &[u8]) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|source| Error::Json {
        origin: origin.to_owned(),
        source,
    })
}

fn open_zip(path: &Path) -> Result<zip::ZipArchive<File>> {
    zip::ZipArchive::new(File::open(path).at(path)?).map_err(|source| Error::Zip {
        path: path.to_owned(),
        source,
    })
}

fn read_entry(zip_path: &Path, name: &str) -> Result<Vec<u8>> {
    let mut archive = open_zip(zip_path)?;
    let mut entry = archive.by_name(name).map_err(|source| Error::Zip {
        path: zip_path.to_owned(),
        source,
    })?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes).at(zip_path)?;
    Ok(bytes)
}

fn extract_maven(installer: &Path, libraries: &Path) -> Result<()> {
    let archive = open_zip(installer)?;
    let names: Vec<String> = archive
        .file_names()
        .filter_map(|name| Some(name.ok()?.into_owned()))
        .filter(|name| name.starts_with("maven/") && !name.ends_with('/'))
        .collect();
    for name in names {
        let target = safe_join(libraries, name.trim_start_matches("maven/"))?;
        files::write(&target, &read_entry(installer, &name)?)?;
    }
    Ok(())
}

fn main_class(jar: &Path) -> Result<String> {
    let manifest = read_entry(jar, "META-INF/MANIFEST.MF")?;
    String::from_utf8_lossy(&manifest)
        .lines()
        .find_map(|line| line.strip_prefix("Main-Class:"))
        .map(|name| name.trim().to_owned())
        .ok_or_else(|| Error::LoaderInstall {
            step: jar.display().to_string(),
            details: "o jar não informa a classe principal".to_owned(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_minecraft_to_neoforge_lines() {
        assert_eq!(neoforge_line("1.21"), ("neoforge", "21.0.".into()));
        assert_eq!(neoforge_line("1.21.1"), ("neoforge", "21.1.".into()));
        assert_eq!(neoforge_line("26.4"), ("neoforge", "26.4.0.".into()));
        assert_eq!(neoforge_line("26.4.1"), ("neoforge", "26.4.1.".into()));
        assert_eq!(neoforge_line("1.20.1"), ("forge", "1.20.1-".into()));
    }

    #[test]
    fn builds_maven_paths() {
        assert_eq!(maven_path("a.b:c:1").unwrap(), "a/b/c/1/c-1.jar");
        assert_eq!(maven_path("a.b:c:1:x@txt").unwrap(), "a/b/c/1/c-1-x.txt");
        assert!(maven_path("a:b").is_err());
    }

    #[test]
    fn loader_libraries_replace_older_ones() {
        let mut version: Version = serde_json::from_str(
            r#"{"id":"1","mainClass":"A","arguments":{"game":["--x"],"jvm":[]},"libraries":[
                {"name":"org.ow2.asm:asm:9.6"},{"name":"org.lwjgl:lwjgl:3"},{"name":"org.lwjgl:lwjgl:3:natives-linux"}]}"#,
        )
        .unwrap();
        let overlay: Overlay = serde_json::from_str(
            r#"{"mainClass":"B","arguments":{"game":["--y"]},"libraries":[{"name":"org.ow2.asm:asm:9.9"}]}"#,
        )
        .unwrap();
        overlay.apply(&mut version, "fabric-1".into());
        let names: Vec<_> = version.libraries.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "org.ow2.asm:asm:9.9",
                "org.lwjgl:lwjgl:3",
                "org.lwjgl:lwjgl:3:natives-linux"
            ]
        );
        assert_eq!(
            (version.id.as_str(), version.main_class.as_str()),
            ("fabric-1", "B")
        );
        assert_eq!(version.arguments.unwrap().game.len(), 2);
    }

    #[test]
    fn orders_versions_by_number() {
        assert!(numbers("47.4.32") > numbers("47.4.9"));
        assert!(numbers("26.4.1.7-beta") > numbers("26.4.1.6-beta"));
    }
}
