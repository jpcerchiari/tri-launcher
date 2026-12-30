//! Cliente da API do Modrinth: busca, versões e dependências.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;

use crate::{
    Error, Result,
    download::Downloader,
    loaders::{Kind as LoaderKind, Loader},
};

const QUILT_API: &str = "qvIfYCYJ";
const FABRIC_API: &str = "P7dR8mSH";
const API: &str = "https://api.modrinth.com/v2";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectType {
    Mod,
    Modpack,
    ResourcePack,
    Shader,
}

impl ProjectType {
    fn as_str(self) -> &'static str {
        match self {
            Self::Mod => "mod",
            Self::Modpack => "modpack",
            Self::ResourcePack => "resourcepack",
            Self::Shader => "shader",
        }
    }

    /// Pasta dentro da instância.
    pub fn folder(self) -> &'static str {
        match self {
            Self::Mod | Self::Modpack => "mods",
            Self::ResourcePack => "resourcepacks",
            Self::Shader => "shaderpacks",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchPage {
    pub hits: Vec<Hit>,
    pub total_hits: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hit {
    pub project_id: String,
    #[serde(default)]
    pub slug: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
    /// Cor principal do projeto, em RGB.
    pub color: Option<u32>,
    #[serde(default)]
    pub featured_gallery: Option<String>,
    #[serde(default)]
    pub gallery: Vec<String>,
    #[serde(default)]
    pub display_categories: Vec<String>,
}

/// O que aparece de um projeto já instalado.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Details {
    pub id: String,
    pub title: String,
    pub description: String,
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProjectVersion {
    pub id: String,
    pub project_id: String,
    pub version_number: String,
    pub version_type: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub changelog: Option<String>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
    pub files: Vec<VersionFile>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Dependency {
    pub version_id: Option<String>,
    pub project_id: Option<String>,
    pub dependency_type: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionFile {
    pub url: String,
    pub filename: String,
    pub primary: bool,
    pub size: u64,
    pub hashes: Hashes,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hashes {
    pub sha1: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Project {
    id: String,
    title: String,
    project_type: ProjectType,
}

/// O que uma instância aceita.
#[derive(Debug, Clone)]
pub struct Target {
    pub minecraft: String,
    pub loader: Option<Loader>,
}

impl Target {
    /// Nomes de loader no Modrinth. O Quilt também abre mods de Fabric.
    fn loaders(&self) -> Vec<&'static str> {
        match self.loader.as_ref().map(|loader| loader.kind) {
            None => Vec::new(),
            Some(LoaderKind::Quilt) => vec!["quilt", "fabric"],
            Some(kind) => vec![kind.as_str()],
        }
    }
}

/// Um projeto escolhido, com a versão que serve na instância.
#[derive(Debug, Clone)]
pub struct Selected {
    pub kind: ProjectType,
    pub title: String,
    pub version: ProjectVersion,
    pub dependency: bool,
}

impl ProjectVersion {
    /// Projetos obrigatórios que o Modrinth identifica.
    pub fn requires(&self) -> Vec<String> {
        self.dependencies
            .iter()
            .filter(|dependency| dependency.dependency_type == "required")
            .filter_map(|dependency| dependency.project_id.clone())
            .collect()
    }

    pub fn file(&self) -> Result<&VersionFile> {
        self.files
            .iter()
            .find(|file| file.primary)
            .or(self.files.first())
            .ok_or_else(|| Error::NoCompatibleVersion(self.project_id.clone()))
    }
}

#[derive(Clone)]
pub struct Modrinth {
    downloader: Downloader,
}

impl Modrinth {
    pub fn new(downloader: Downloader) -> Self {
        Self { downloader }
    }

    pub async fn search(
        &self,
        query: &str,
        kind: ProjectType,
        target: Option<&Target>,
        category: Option<&str>,
        offset: u32,
    ) -> Result<SearchPage> {
        let mut facets = vec![vec![format!("project_type:{}", kind.as_str())]];
        if let Some(category) = category {
            facets.push(vec![format!("categories:{category}")]);
        }
        if let Some(target) = target {
            facets.push(vec![format!("versions:{}", target.minecraft)]);
            let loaders = target.loaders();
            if kind == ProjectType::Mod && !loaders.is_empty() {
                facets.push(loaders.iter().map(|l| format!("categories:{l}")).collect());
            }
        }
        self.get(
            "search",
            &[
                ("query", query.to_owned()),
                ("facets", json!(facets).to_string()),
                ("offset", offset.to_string()),
                ("limit", "20".to_owned()),
            ],
        )
        .await
    }

    /// Versões donas dos arquivos, pelo SHA-1. As que não estão no Modrinth
    /// faltam.
    pub async fn versions_of(&self, hashes: &[String]) -> Result<HashMap<String, ProjectVersion>> {
        if hashes.is_empty() {
            return Ok(HashMap::new());
        }
        let found = self
            .downloader
            .client()
            .post(format!("{API}/version_files"))
            .json(&json!({ "hashes": hashes, "algorithm": "sha1" }))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(found)
    }

    /// Projetos dos arquivos, pelo SHA-1. Os que não estão no Modrinth faltam.
    pub async fn details(&self, hashes: &[String]) -> Result<HashMap<String, Details>> {
        let files = self.versions_of(hashes).await?;
        let ids: Vec<&str> = files
            .values()
            .map(|file| file.project_id.as_str())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let projects = self.projects(&ids).await?;
        Ok(files
            .into_iter()
            .filter_map(|(hash, file)| Some((hash, projects.get(&file.project_id)?.clone())))
            .collect())
    }

    /// Projetos pelo ID. Os que não existem mais faltam.
    pub async fn projects(&self, ids: &[&str]) -> Result<HashMap<String, Details>> {
        let found: Vec<Details> = self.many("projects", ids).await?;
        Ok(found.into_iter().map(|one| (one.id.clone(), one)).collect())
    }

    /// Versões pelo ID. As que não existem mais faltam.
    pub async fn versions_by_id(&self, ids: &[&str]) -> Result<HashMap<String, ProjectVersion>> {
        let found: Vec<ProjectVersion> = self.many("versions", ids).await?;
        Ok(found.into_iter().map(|one| (one.id.clone(), one)).collect())
    }

    async fn many<T: DeserializeOwned>(&self, path: &str, ids: &[&str]) -> Result<Vec<T>> {
        let mut found = Vec::new();
        // Os ids vão no endereço, que tem tamanho limitado.
        for ids in ids.chunks(200) {
            let page: Vec<T> = self.get(path, &[("ids", json!(ids).to_string())]).await?;
            found.extend(page);
        }
        Ok(found)
    }

    pub async fn version(&self, id: &str) -> Result<ProjectVersion> {
        self.get(&format!("version/{id}"), &[]).await
    }

    /// Dos arquivos, os que não são os mais novos que servem na instância.
    /// Pode incluir versões de teste.
    pub async fn outdated(
        &self,
        hashes: &[String],
        kind: ProjectType,
        target: &Target,
    ) -> Result<HashSet<String>> {
        let found = self.latest(hashes, kind, target).await?;
        Ok(found
            .into_iter()
            .filter(|(hash, latest)| latest.files.iter().all(|file| file.hashes.sha1 != *hash))
            .map(|(hash, _)| hash)
            .collect())
    }

    /// Versão mais nova do projeto de cada arquivo que serve no destino. Pode
    /// ser uma de teste; sem nenhuma, o arquivo falta.
    pub async fn latest(
        &self,
        hashes: &[String],
        kind: ProjectType,
        target: &Target,
    ) -> Result<HashMap<String, ProjectVersion>> {
        if hashes.is_empty() {
            return Ok(HashMap::new());
        }
        let mut query = json!({
            "hashes": hashes,
            "algorithm": "sha1",
            "game_versions": [target.minecraft],
        });
        if kind == ProjectType::Mod {
            query["loaders"] = json!(target.loaders());
        }
        let found: HashMap<String, ProjectVersion> = self
            .downloader
            .client()
            .post(format!("{API}/version_files/update"))
            .json(&query)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(found)
    }

    /// Versão mais nova que serve, preferindo as estáveis.
    pub async fn best_version(
        &self,
        project: &str,
        kind: ProjectType,
        target: Option<&Target>,
    ) -> Result<ProjectVersion> {
        pick(self.versions(project, kind, target).await?)
            .ok_or_else(|| Error::NoCompatibleVersion(project.to_owned()))
    }

    /// Versões mais novas que a instalada, a começar pela recomendada. Vazio
    /// se não houver uma melhor.
    pub async fn newer(
        &self,
        project: &str,
        kind: ProjectType,
        target: Option<&Target>,
        current: &str,
    ) -> Result<Vec<ProjectVersion>> {
        Ok(newer(self.versions(project, kind, target).await?, current))
    }

    /// Versões que servem, da mais nova para a mais antiga.
    async fn versions(
        &self,
        project: &str,
        kind: ProjectType,
        target: Option<&Target>,
    ) -> Result<Vec<ProjectVersion>> {
        let mut query = Vec::new();
        if let Some(target) = target {
            query.push(("game_versions", json!([target.minecraft]).to_string()));
            if kind == ProjectType::Mod {
                query.push(("loaders", json!(target.loaders()).to_string()));
            }
        }
        self.get(&format!("project/{project}/version"), &query)
            .await
    }

    /// Escolhe a versão de um projeto e de tudo que ele exige, pulando as
    /// dependências que a instância já tem.
    pub async fn resolve(
        &self,
        project: &str,
        target: &Target,
        installed: &HashSet<String>,
    ) -> Result<Vec<Selected>> {
        let mut queue = VecDeque::from([(Some(project.to_owned()), None::<String>)]);
        let mut seen = HashSet::new();
        let mut out: Vec<Selected> = Vec::new();
        while let Some((project, version_id)) = queue.pop_front() {
            let first = out.is_empty();
            let skip = |id: &str, seen: &HashSet<String>| {
                seen.contains(id) || (!first && installed.contains(id))
            };
            // Uma versão fixada só serve se for para o mesmo Minecraft; o
            // projeto, quando informado, sempre dá uma versão compatível.
            let project = match (project, version_id) {
                (Some(project), _) => project,
                (None, Some(version)) => self.version(&version).await?.project_id,
                (None, None) => continue,
            };
            if skip(&project, &seen) {
                continue;
            }
            let info: Project = self.get(&format!("project/{project}"), &[]).await?;
            if skip(&info.id, &seen) {
                continue;
            }
            if info.project_type == ProjectType::Mod && target.loader.is_none() {
                return Err(Error::NeedsLoader);
            }
            let version = match self
                .best_version(&info.id, info.project_type, Some(target))
                .await
            {
                // O Quilt também abre a API do Fabric, que existe em mais versões.
                Err(Error::NoCompatibleVersion(_)) if info.id == QUILT_API => {
                    seen.insert(info.id);
                    queue.push_back((Some(FABRIC_API.to_owned()), None));
                    continue;
                }
                Err(Error::NoCompatibleVersion(_)) => {
                    return Err(Error::NoCompatibleVersion(info.title));
                }
                other => other?,
            };
            for dependency in &version.dependencies {
                if dependency.dependency_type == "required" {
                    queue.push_back((dependency.project_id.clone(), dependency.version_id.clone()));
                }
            }
            seen.insert(project);
            seen.insert(info.id);
            out.push(Selected {
                kind: info.project_type,
                title: info.title,
                version,
                dependency: !first,
            });
        }
        Ok(out)
    }

    async fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, String)]) -> Result<T> {
        let mut url = reqwest::Url::parse(&format!("{API}/{path}"))
            .map_err(|_| Error::UnsafePath(path.to_owned()))?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        self.downloader.json(url.as_str()).await
    }
}

/// Posição da recomendada; a API devolve da mais nova para a mais antiga.
fn recommended(all: &[ProjectVersion]) -> usize {
    all.iter()
        .position(|v| v.version_type == "release")
        .unwrap_or(0)
}

fn pick(all: Vec<ProjectVersion>) -> Option<ProjectVersion> {
    let best = recommended(&all);
    all.into_iter().nth(best)
}

fn newer(mut all: Vec<ProjectVersion>, current: &str) -> Vec<ProjectVersion> {
    let best = recommended(&all);
    let here = all
        .iter()
        .position(|v| v.id == current)
        .unwrap_or(all.len());
    // Quem usa uma versão de teste não volta para uma estável mais antiga.
    all.truncate(here);
    let mut found: Vec<_> = all.into_iter().skip(best).collect();
    if let Some(kind) = found.first().map(|v| v.version_type.clone()) {
        found.retain(|v| v.version_type == kind);
    }
    found
}

/// Índice dentro de um `.mrpack`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackIndex {
    pub name: String,
    pub files: Vec<PackFile>,
    pub dependencies: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackFile {
    pub path: String,
    pub hashes: Hashes,
    #[serde(default)]
    pub env: HashMap<String, String>,
    pub downloads: Vec<String>,
    pub file_size: u64,
}

impl PackFile {
    pub fn for_client(&self) -> bool {
        self.env
            .get("client")
            .is_none_or(|env| env != "unsupported")
    }

    /// Só os sites que o formato permite; o hash ainda é conferido depois.
    pub fn url(&self) -> Result<&str> {
        self.downloads
            .iter()
            .find(|url| allowed_url(url))
            .map(String::as_str)
            .ok_or_else(|| Error::ForbiddenSource(self.path.clone()))
    }
}

pub(crate) fn allowed_url(url: &str) -> bool {
    const HOSTS: [&str; 4] = [
        "cdn.modrinth.com",
        "github.com",
        "raw.githubusercontent.com",
        "gitlab.com",
    ];
    reqwest::Url::parse(url).is_ok_and(|url| {
        url.scheme() == "https" && url.host_str().is_some_and(|host| HOSTS.contains(&host))
    })
}

/// Nome de cada loader no índice.
pub(crate) const PACK_LOADERS: [(&str, LoaderKind); 4] = [
    ("fabric-loader", LoaderKind::Fabric),
    ("quilt-loader", LoaderKind::Quilt),
    ("neoforge", LoaderKind::NeoForge),
    ("forge", LoaderKind::Forge),
];

impl PackIndex {
    pub fn target(&self) -> Result<Target> {
        let minecraft = self
            .dependencies
            .get("minecraft")
            .cloned()
            .ok_or_else(|| Error::UnknownVersion(self.name.clone()))?;
        let loader = PACK_LOADERS.into_iter().find_map(|(name, kind)| {
            Some(Loader {
                kind,
                version: self.dependencies.get(name)?.clone(),
            })
        });
        Ok(Target { minecraft, loader })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_files_only_come_from_allowed_hosts() {
        let mut file: PackFile = serde_json::from_str(
            r#"{"path":"mods/a.jar","hashes":{"sha1":"x"},"fileSize":1,
                "downloads":["https://evil.example/a.jar","http://cdn.modrinth.com/a.jar","https://cdn.modrinth.com/a.jar"]}"#,
        )
        .unwrap();
        assert_eq!(file.url().unwrap(), "https://cdn.modrinth.com/a.jar");
        file.downloads = vec!["https://cdn.modrinth.com.evil.example/a.jar".into()];
        assert!(matches!(file.url(), Err(Error::ForbiddenSource(_))));
    }

    #[test]
    fn prefers_stable_versions() {
        let version = |id: &str, kind: &str| ProjectVersion {
            id: id.into(),
            project_id: "p".into(),
            version_number: id.into(),
            version_type: kind.into(),
            changelog: None,
            game_versions: Vec::new(),
            loaders: Vec::new(),
            dependencies: Vec::new(),
            files: Vec::new(),
        };
        let best = pick(vec![
            version("3", "beta"),
            version("2", "release"),
            version("1", "release"),
        ]);
        assert_eq!(best.unwrap().id, "2");
        assert_eq!(pick(vec![version("3", "beta")]).unwrap().id, "3");

        let all = || {
            vec![
                version("5", "beta"),
                version("4", "release"),
                version("3", "beta"),
                version("2", "release"),
                version("1", "release"),
            ]
        };
        let ids = |current: &str| -> Vec<String> {
            newer(all(), current).into_iter().map(|v| v.id).collect()
        };
        assert_eq!(ids("1"), ["4", "2"]);
        assert_eq!(ids("3"), ["4"]);
        assert!(ids("4").is_empty());
        assert!(ids("5").is_empty());
    }
}
