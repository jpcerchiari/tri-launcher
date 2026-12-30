//! Mods, resource packs, shaders e modpacks de cada instância.
//!
//! Cada arquivo fica uma vez em `store/`, com o hash como nome, e as
//! instâncias apontam para ele por hardlink. Toda mudança guarda antes o
//! estado anterior em `history/`, para poder ser desfeita.

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result,
    config::{self, GameConfig},
    download::{Check, Downloader, Job, Progress},
    error::IoContext,
    files,
    install::{blocking, link_or_copy},
    instances::{Instance, Instances},
    loaders::Loader,
    modrinth::{Modrinth, PackIndex, ProjectType, ProjectVersion, Target},
    paths::{Paths, safe_join},
};

mod changes;
mod code;
mod friend;
mod live;
mod migrate;
pub mod performance;
mod share;
mod shared;

pub use changes::Changes;
pub use code::{Code, Preview};
pub(crate) use code::{MAX_CODE, sealed, unsealed};
pub use friend::{Choice, Entry, print_of};
pub use live::{Outcome, Pending, Queued};
pub use migrate::Migration;
pub use performance::{Level, Plan};
pub use share::Shared;

const HISTORY_LIMIT: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub kind: ProjectType,
    pub title: String,
    /// Caminho dentro da pasta do jogo.
    pub path: String,
    pub sha1: String,
    pub project: Option<String>,
    pub version: Option<String>,
    #[serde(default)]
    pub version_number: String,
    /// Veio porque outro item precisa dele.
    #[serde(default)]
    pub dependency: bool,
    #[serde(default)]
    pub from_pack: bool,
    /// Fica no armazenamento, mas fora da pasta do jogo.
    #[serde(default)]
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pack {
    pub project: String,
    pub version: String,
    pub version_number: String,
    pub title: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub pack: Option<Pack>,
    pub items: Vec<Item>,
}

/// Estado guardado antes de uma mudança.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Snapshot {
    state: State,
    version: String,
    loader: Option<Loader>,
    /// Arquivos que não existiam antes da mudança.
    added: Vec<String>,
    /// Arquivos copiados para `files/` porque seriam sobrescritos.
    replaced: Vec<String>,
    /// Linhas anteriores do `options.txt`; `None` se ela não existia.
    options: Vec<config::Line>,
    performance: Option<Level>,
    /// O jogo ainda não abriu depois da mudança.
    trial: bool,
}

/// O que acompanha uma mudança de estado.
#[derive(Default)]
struct Change {
    /// Modpack de onde tirar os arquivos soltos.
    archive: Option<PathBuf>,
    /// Linhas novas do `options.txt`.
    options: Vec<config::Line>,
    /// Deve ser desfeita se o jogo não abrir.
    trial: bool,
}

/// Uma atualização disponível.
#[derive(Debug, Clone, Serialize)]
pub struct Update {
    /// Arquivo instalado; ausente no modpack.
    pub sha1: Option<String>,
    pub title: String,
    pub from: String,
    /// Identificador da versão nova no Modrinth.
    pub version: String,
    pub to: String,
    /// Minecraft que o modpack passa a usar.
    pub minecraft: Option<String>,
    /// Da versão mais nova para a mais antiga.
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Note {
    pub version: String,
    pub text: String,
}

const MAX_NOTES: usize = 5;
const MAX_NOTE: usize = 4000;

impl Update {
    /// `None` se não há versão mais nova.
    fn new(
        sha1: Option<&String>,
        title: &str,
        from: &str,
        newer: Vec<ProjectVersion>,
    ) -> Option<Self> {
        let best = newer.first()?;
        Some(Self {
            sha1: sha1.cloned(),
            title: title.to_owned(),
            from: from.to_owned(),
            version: best.id.clone(),
            to: best.version_number.clone(),
            minecraft: sha1
                .is_none()
                .then(|| best.game_versions.last().cloned())
                .flatten(),
            notes: newer
                .iter()
                .filter_map(|version| {
                    let text = version.changelog.as_deref()?.trim();
                    (!text.is_empty()).then(|| Note {
                        version: version.version_number.clone(),
                        text: text.chars().take(MAX_NOTE).collect(),
                    })
                })
                .take(MAX_NOTES)
                .collect(),
        })
    }
}

type Report<'a> = &'a (dyn Fn(Progress) + Sync);

#[derive(Clone)]
pub struct Content {
    store: PathBuf,
    downloader: Downloader,
    api: Modrinth,
    instances: Instances,
}

/// Um modpack baixado e lido, pronto para entrar em uma instância.
struct LoadedPack {
    archive: PathBuf,
    pack: Pack,
    target: Target,
    items: Vec<Item>,
}

impl Content {
    pub fn new(paths: &Paths, downloader: Downloader, instances: Instances) -> Self {
        Self {
            store: paths.root.join("store"),
            api: Modrinth::new(downloader.clone()),
            downloader,
            instances,
        }
    }

    pub fn api(&self) -> &Modrinth {
        &self.api
    }

    pub fn state(&self, id: &str) -> Result<State> {
        files::read_or_default(&self.instances.dir(id)?.join("content.json"))
    }

    pub fn can_undo(&self, id: &str) -> Result<bool> {
        Ok(!self.history(id)?.is_empty())
    }

    /// Instala um projeto e o que ele exige. Se já existir, troca a versão.
    pub async fn add(&self, id: &str, project: &str, report: Report<'_>) -> Result<()> {
        let instance = self.instances.get(id)?;
        let old = self.state(id)?;
        let picked = self.pick(&instance, &old, project, report).await?;
        let mut new = old.clone();
        for Queued { item, replaces } in picked {
            match new
                .items
                .iter_mut()
                .find(|one| Some(&one.path) == replaces.as_ref())
            {
                Some(entry) => *entry = item,
                None => put(&mut new.items, item),
            }
        }
        self.commit(instance, old, new, Change::default()).await
    }

    /// Escolhe e baixa um projeto e o que ele exige, sem mexer na instância.
    async fn pick(
        &self,
        instance: &Instance,
        state: &State,
        project: &str,
        report: Report<'_>,
    ) -> Result<Vec<Queued>> {
        let projects = self.projects(state).await?;
        let installed: HashSet<String> = projects.values().cloned().collect();
        let selected = self
            .api
            .resolve(project, &target(instance), &installed)
            .await?;
        let mut jobs = Vec::new();
        let mut picked = Vec::new();
        for choice in selected {
            let previous = state.items.iter().find(|i| {
                let project = Some(&choice.version.project_id);
                projects.get(&i.sha1) == project || i.disabled && i.project.as_ref() == project
            });
            // Trocar a versão tiraria o item do modpack.
            if previous.is_some_and(|item| item.from_pack) {
                return Err(Error::PackItem);
            }
            let mut item = item(choice.kind, choice.title, &choice.version)?;
            item.dependency = choice.dependency;
            jobs.push(self.job(&choice.version)?);
            picked.push(Queued {
                item,
                replaces: previous.map(|item| item.path.clone()),
            });
        }
        self.downloader.all(&jobs, Check::Size, report).await?;
        Ok(picked)
    }

    /// Remove um item. Os de um modpack só saem com ele.
    pub async fn remove(&self, id: &str, path: &str) -> Result<()> {
        let instance = self.instances.get(id)?;
        let old = self.state(id)?;
        let mut new = old.clone();
        new.items.retain(|item| item.path != path);
        if old
            .items
            .iter()
            .any(|item| item.path == path && item.from_pack)
        {
            return Err(Error::PackItem);
        }
        self.commit(instance, old, new, Change::default()).await
    }

    /// Tira um mod, tenha ele vindo do launcher ou não. Os que a pessoa pôs à
    /// mão vão para a lixeira.
    pub async fn discard(&self, id: &str, path: &str) -> Result<()> {
        if self.state(id)?.items.iter().any(|item| item.path == path) {
            return self.remove(id, path).await;
        }
        if !path.starts_with("mods/") {
            return Err(Error::UnsafePath(path.to_owned()));
        }
        let file = safe_join(&self.instances.game_dir(id)?, path)?;
        trash::delete(file).map_err(|e| Error::Trash(e.to_string()))
    }

    /// Desativa um mod sem removê-lo, ou o ativa de novo. Se o jogo não abrir
    /// depois, a mudança é desfeita.
    pub async fn set_enabled(&self, id: &str, path: &str, enabled: bool) -> Result<()> {
        let old = self.state(id)?;
        let mut new = old.clone();
        for item in new.items.iter_mut().filter(|item| item.path == path) {
            item.can_switch()?;
            item.disabled = !enabled;
        }
        if new == old {
            return Ok(());
        }
        let change = Change {
            trial: true,
            ..Change::default()
        };
        self.commit(self.instances.get(id)?, old, new, change).await
    }

    /// Desativa mods que impedem o jogo de abrir.
    pub async fn disable(&self, id: &str, paths: &[String]) -> Result<()> {
        let old = self.state(id)?;
        let mut new = old.clone();
        for item in new
            .items
            .iter_mut()
            .filter(|item| paths.contains(&item.path))
        {
            item.can_switch()?;
            item.disabled = true;
        }
        let change = Change::default();
        self.commit(self.instances.get(id)?, old, new, change).await
    }

    pub(crate) fn instances(&self) -> &Instances {
        &self.instances
    }

    /// Projeto de cada arquivo em uso, pelo SHA-1. Os do modpack não guardam o
    /// seu.
    async fn projects(&self, state: &State) -> Result<HashMap<String, String>> {
        let mut known = HashMap::new();
        let mut unknown = Vec::new();
        for item in state.items.iter().filter(|item| !item.disabled) {
            match &item.project {
                Some(project) => {
                    known.insert(item.sha1.clone(), project.clone());
                }
                None => unknown.push(item.sha1.clone()),
            }
        }
        let found = self.api.versions_of(&unknown).await?;
        known.extend(found.into_iter().map(|(sha1, v)| (sha1, v.project_id)));
        Ok(known)
    }

    /// Atualizações disponíveis para o modpack e para o que não veio dele.
    pub async fn updates(&self, id: &str) -> Result<Vec<Update>> {
        let instance = self.instances.get(id)?;
        let state = self.state(id)?;
        let target = target(&instance);
        let mut found = Vec::new();
        // Quem acompanha um modpack compartilhado recebe a versão do dono.
        if let Some(pack) = state.pack.as_ref().filter(|_| !instance.follows) {
            let newer = self
                .api
                .newer(&pack.project, ProjectType::Modpack, None, &pack.version)
                .await?;
            found.extend(Update::new(None, &pack.title, &pack.version_number, newer));
        }
        // Os itens do modpack ficam na versão que ele escolheu.
        let loose: Vec<&Item> = state
            .items
            .iter()
            .filter(|item| !item.from_pack && item.project.is_some() && item.version.is_some())
            .collect();
        let mut outdated = HashSet::new();
        for kind in [
            ProjectType::Mod,
            ProjectType::ResourcePack,
            ProjectType::Shader,
        ] {
            let hashes: Vec<String> = loose
                .iter()
                .filter(|item| item.kind == kind)
                .map(|item| item.sha1.clone())
                .collect();
            outdated.extend(self.api.outdated(&hashes, kind, &target).await?);
        }
        let checks = loose
            .into_iter()
            .filter(|item| outdated.contains(&item.sha1))
            .map(|item| {
                let target = &target;
                async move {
                    let project = item.project.as_deref().unwrap_or_default();
                    let version = item.version.as_deref().unwrap_or_default();
                    let newer = self
                        .api
                        .newer(project, item.kind, Some(target), version)
                        .await?;
                    Ok::<_, Error>(Update::new(
                        Some(&item.sha1),
                        &item.title,
                        &item.version_number,
                        newer,
                    ))
                }
            })
            // Em uma lista, e não um a um, para o tipo não depender da vida
            // de cada item.
            .collect::<Vec<_>>();
        let mut checks = stream::iter(checks).buffered(8);
        while let Some(update) = checks.next().await {
            found.extend(update?);
        }
        Ok(found)
    }

    /// Instala as versões escolhidas em `updates` e o que elas passaram a
    /// exigir. Devolve quantos itens mudaram.
    pub async fn update(&self, id: &str, picks: &[String], report: Report<'_>) -> Result<usize> {
        let mut instance = self.instances.get(id)?;
        let old = self.state(id)?;
        let mut new = old.clone();
        let mut change = Change {
            trial: true,
            ..Change::default()
        };
        let mut chosen = Vec::new();
        for pick in picks {
            chosen.push(self.api.version(pick).await?);
        }
        let mut moved = false;
        if let Some(pack) = old.pack.as_ref().filter(|_| !instance.follows)
            && let Some(index) = chosen.iter().position(|v| v.project_id == pack.project)
        {
            let version = chosen.swap_remove(index);
            let loaded = self.load_pack(version, pack.title.clone(), report).await?;
            let kind = |loader: &Option<Loader>| loader.as_ref().map(|loader| loader.kind);
            moved = instance.version != loaded.target.minecraft
                || kind(&instance.loader) != kind(&loaded.target.loader);
            instance.version = loaded.target.minecraft;
            instance.loader = loaded.target.loader;
            new.items.retain(|item| !item.from_pack);
            new.items.extend(loaded.items);
            new.pack = Some(loaded.pack);
            change.archive = Some(loaded.archive);
        }
        let target = target(&instance);
        let mut jobs = Vec::new();
        let mut needed = Vec::new();
        for entry in new.items.iter_mut().filter(|item| !item.from_pack) {
            let Some(project) = &entry.project else {
                continue;
            };
            let best = if moved {
                // O modpack trocou de Minecraft, e o resto precisa acompanhar.
                match self
                    .api
                    .best_version(project, entry.kind, Some(&target))
                    .await
                {
                    Err(Error::NoCompatibleVersion(_)) => continue,
                    other => other?,
                }
            } else {
                match chosen.iter().find(|v| v.project_id == *project) {
                    Some(version) => version.clone(),
                    None => continue,
                }
            };
            if entry.version.as_ref() != Some(&best.id) {
                jobs.push(self.job(&best)?);
                let (dependency, disabled) = (entry.dependency, entry.disabled);
                *entry = item(entry.kind, entry.title.clone(), &best)?;
                entry.dependency = dependency;
                entry.disabled = disabled;
                needed.extend(best.requires());
            }
        }
        let mut installed: HashSet<String> = self.projects(&new).await?.into_values().collect();
        for project in needed {
            if installed.contains(&project) {
                continue;
            }
            for choice in self.api.resolve(&project, &target, &installed).await? {
                installed.insert(choice.version.project_id.clone());
                jobs.push(self.job(&choice.version)?);
                let mut added = item(choice.kind, choice.title, &choice.version)?;
                added.dependency = true;
                put(&mut new.items, added);
            }
        }
        if new == old {
            return Ok(0);
        }
        let changed = new.items.iter().filter(|i| !old.items.contains(i)).count();
        self.downloader.all(&jobs, Check::Size, report).await?;
        self.commit(instance, old, new, change).await?;
        Ok(changed.max(1))
    }

    /// Se a última mudança ainda não passou por uma partida, a versão do
    /// Minecraft de antes dela.
    pub fn on_trial(&self, id: &str) -> Result<Option<String>> {
        let Some(entry) = self.history(id)?.pop() else {
            return Ok(None);
        };
        let snapshot = read_snapshot(&entry)?;
        Ok(snapshot.trial.then_some(snapshot.version))
    }

    /// O jogo abriu com a última mudança.
    pub fn settle(&self, id: &str) -> Result<()> {
        let Some(entry) = self.history(id)?.pop() else {
            return Ok(());
        };
        let mut snapshot = read_snapshot(&entry)?;
        snapshot.trial = false;
        files::write_json(&entry.join("snapshot.json"), &snapshot)
    }

    /// Cria uma instância a partir de um modpack, na versão pedida ou na mais
    /// nova.
    pub async fn create_from_pack(
        &self,
        project: &str,
        version: Option<&str>,
        title: &str,
        config: &GameConfig,
        report: Report<'_>,
    ) -> Result<Instance> {
        let best = match version {
            Some(version) => self.api.version(version).await?,
            None => {
                self.api
                    .best_version(project, ProjectType::Modpack, None)
                    .await?
            }
        };
        // Tudo é baixado antes, para uma falha não deixar instância pela metade.
        let loaded = self.load_pack(best, title.to_owned(), report).await?;
        let instance = self.instances.create(
            title,
            &loaded.target.minecraft,
            loaded.target.loader,
            config,
        )?;
        let state = State {
            pack: Some(loaded.pack),
            items: loaded.items,
        };
        self.fill(&instance, state, Some(loaded.archive)).await?;
        Ok(instance)
    }

    /// Põe o primeiro conteúdo em uma instância recém-criada.
    async fn fill(
        &self,
        instance: &Instance,
        state: State,
        archive: Option<PathBuf>,
    ) -> Result<()> {
        let change = Change {
            archive,
            ..Change::default()
        };
        self.commit(instance.clone(), State::default(), state, change)
            .await?;
        // A criação não é uma mudança que se desfaz: exclui-se a instância.
        for entry in self.history(&instance.id)? {
            fs::remove_dir_all(&entry).at(&entry)?;
        }
        Ok(())
    }

    async fn load_pack(
        &self,
        version: ProjectVersion,
        title: String,
        report: Report<'_>,
    ) -> Result<LoadedPack> {
        let job = self.job(&version)?;
        let archive = job.path.clone();
        self.downloader.all(&[job], Check::Size, report).await?;
        let (_, target, items) = self.fetch(&archive, report).await?;
        Ok(LoadedPack {
            archive,
            pack: Pack {
                project: version.project_id,
                version: version.id,
                version_number: version.version_number,
                title,
            },
            target,
            items,
        })
    }

    /// Lê um `.mrpack` e baixa os arquivos dele. Devolve também o nome.
    async fn fetch(
        &self,
        archive: &Path,
        report: Report<'_>,
    ) -> Result<(String, Target, Vec<Item>)> {
        let index: PackIndex = read_index(archive)?;
        let target = index.target()?;
        let mut jobs = Vec::new();
        let mut items = Vec::new();
        for file in index.files.iter().filter(|file| file.for_client()) {
            safe_join(Path::new(""), &file.path)?;
            jobs.push(Job {
                url: file.url()?.to_owned(),
                path: self.stored(&file.hashes.sha1)?,
                sha1: Some(file.hashes.sha1.clone()),
                size: Some(file.file_size),
            });
            let name = file.path.rsplit('/').next().unwrap_or(&file.path);
            items.push(Item {
                kind: if file.path.starts_with("resourcepacks/") {
                    ProjectType::ResourcePack
                } else if file.path.starts_with("shaderpacks/") {
                    ProjectType::Shader
                } else {
                    ProjectType::Mod
                },
                title: name
                    .rsplit_once('.')
                    .map_or(name, |(name, _)| name)
                    .to_owned(),
                path: file.path.clone(),
                sha1: file.hashes.sha1.clone(),
                project: None,
                version: None,
                version_number: String::new(),
                dependency: false,
                from_pack: true,
                disabled: false,
            });
        }
        self.downloader.all(&jobs, Check::Size, report).await?;
        Ok((index.name, target, items))
    }

    fn stored(&self, sha1: &str) -> Result<PathBuf> {
        if sha1.len() != 40 || !sha1.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::UnsafePath(sha1.to_owned()));
        }
        Ok(self.store.join(&sha1[..2]).join(sha1))
    }

    fn job(&self, version: &ProjectVersion) -> Result<Job> {
        let file = version.file()?;
        Ok(Job {
            url: file.url.clone(),
            path: self.stored(&file.hashes.sha1)?,
            sha1: Some(file.hashes.sha1.clone()),
            size: Some(file.size),
        })
    }

    fn history(&self, id: &str) -> Result<Vec<PathBuf>> {
        let dir = self.instances.dir(id)?.join("history");
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e).at(&dir),
        };
        let mut all: Vec<_> = entries
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| path.join("snapshot.json").exists())
            .collect();
        all.sort();
        Ok(all)
    }

    async fn commit(
        &self,
        instance: Instance,
        old: State,
        new: State,
        change: Change,
    ) -> Result<()> {
        let this = self.clone();
        blocking(move || this.commit_now(&instance, old, &new, change)).await
    }

    fn commit_now(
        &self,
        instance: &Instance,
        old: State,
        new: &State,
        change: Change,
    ) -> Result<()> {
        let game_dir = self.instances.game_dir(&instance.id)?;
        let dir = self.instances.dir(&instance.id)?;
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_millis());
        let entry = dir.join("history").join(format!("{millis:015}"));
        let before = self.instances.get(&instance.id)?;

        let managed: HashMap<&str, &str> = old
            .items
            .iter()
            .filter(|item| !item.disabled)
            .map(|item| (item.path.as_str(), item.sha1.as_str()))
            .collect();
        let wanted: HashMap<&str, &str> = new
            .items
            .iter()
            .filter(|item| !item.disabled)
            .map(|item| (item.path.as_str(), item.sha1.as_str()))
            .collect();
        let links: Vec<_> = wanted
            .iter()
            .filter(|(path, sha1)| managed.get(*path) != Some(*sha1))
            .collect();
        // Quem já jogou tem suas próprias opções; o modpack não as troca.
        let keep_options = game_dir.join("options.txt").exists();
        let overrides = match &change.archive {
            Some(pack) => read_overrides(pack, keep_options)?,
            None => Vec::new(),
        };

        // O registro para desfazer vem antes de qualquer alteração.
        let mut snapshot = Snapshot {
            version: before.version,
            loader: before.loader,
            performance: before.performance,
            trial: change.trial,
            ..Snapshot::default()
        };
        let touched = links
            .iter()
            .map(|(path, _)| **path)
            .filter(|path| !managed.contains_key(path))
            .chain(overrides.iter().map(|(path, _)| path.as_str()));
        let mut seen = HashSet::new();
        for path in touched {
            if !seen.insert(path) || managed.contains_key(path) {
                continue;
            }
            let current = safe_join(&game_dir, path)?;
            if current.exists() {
                let backup = safe_join(&entry.join("files"), path)?;
                if let Some(parent) = backup.parent() {
                    fs::create_dir_all(parent).at(parent)?;
                }
                fs::copy(&current, &backup).at(&backup)?;
                snapshot.replaced.push(path.to_owned());
            } else if !wanted.contains_key(path) {
                snapshot.added.push(path.to_owned());
            }
        }
        snapshot.state = old.clone();
        snapshot.options = config::current(&game_dir, &change.options)?;
        files::write_json(&entry.join("snapshot.json"), &snapshot)?;

        for (path, sha1) in &managed {
            if wanted.get(path) != Some(sha1) {
                remove_file(&safe_join(&game_dir, path)?)?;
            }
        }
        for (path, sha1) in links {
            self.link(&game_dir, path, sha1)?;
        }
        for (path, bytes) in &overrides {
            files::write(&safe_join(&game_dir, path)?, bytes)?;
        }
        config::edit(&game_dir, |_| change.options)?;
        files::write_json(&dir.join("content.json"), new)?;
        let mut saved = self.instances.get(&instance.id)?;
        saved.version.clone_from(&instance.version);
        saved.loader.clone_from(&instance.loader);
        saved.performance = instance.performance;
        self.instances.save(&saved)?;

        let history = self.history(&instance.id)?;
        for old in &history[..history.len().saturating_sub(HISTORY_LIMIT)] {
            fs::remove_dir_all(old).at(old)?;
        }
        Ok(())
    }

    /// Volta ao estado anterior à última mudança.
    pub fn undo(&self, id: &str) -> Result<()> {
        let Some(entry) = self.history(id)?.pop() else {
            return Ok(());
        };
        let snapshot = read_snapshot(&entry)?;
        let game_dir = self.instances.game_dir(id)?;
        let current = self.state(id)?;
        for item in current.items.iter().filter(|item| !item.disabled) {
            if !snapshot
                .state
                .items
                .iter()
                .any(|i| i.path == item.path && i.sha1 == item.sha1 && !i.disabled)
            {
                remove_file(&safe_join(&game_dir, &item.path)?)?;
            }
        }
        for path in &snapshot.added {
            remove_file(&safe_join(&game_dir, path)?)?;
        }
        for path in &snapshot.replaced {
            let backup = safe_join(&entry.join("files"), path)?;
            let target = safe_join(&game_dir, path)?;
            files::write(&target, &fs::read(&backup).at(&backup)?)?;
        }
        for item in &snapshot.state.items {
            if !item.disabled && !safe_join(&game_dir, &item.path)?.exists() {
                self.link(&game_dir, &item.path, &item.sha1)?;
            }
        }
        config::edit(&game_dir, |_| snapshot.options)?;
        let dir = self.instances.dir(id)?;
        files::write_json(&dir.join("content.json"), &snapshot.state)?;
        let mut instance = self.instances.get(id)?;
        instance.version = snapshot.version;
        instance.loader = snapshot.loader;
        instance.performance = snapshot.performance;
        self.instances.save(&instance)?;
        fs::remove_dir_all(&entry).at(&entry)
    }

    fn link(&self, game_dir: &Path, path: &str, sha1: &str) -> Result<()> {
        let target = safe_join(game_dir, path)?;
        remove_file(&target)?;
        link_or_copy(&self.stored(sha1)?, &target)
    }
}

fn read_snapshot(entry: &Path) -> Result<Snapshot> {
    let path = entry.join("snapshot.json");
    serde_json::from_slice(&fs::read(&path).at(&path)?).map_err(|source| Error::Json {
        origin: path.display().to_string(),
        source,
    })
}

fn target(instance: &Instance) -> Target {
    Target {
        minecraft: instance.version.clone(),
        loader: instance.loader.clone(),
    }
}

impl Item {
    /// Só mods são desativados, e os de um modpack não mudam.
    fn can_switch(&self) -> Result<()> {
        if self.from_pack || self.kind != ProjectType::Mod {
            return Err(Error::PackItem);
        }
        Ok(())
    }
}

/// Acrescenta um item no lugar do mesmo projeto, se ele estava desativado.
fn put(items: &mut Vec<Item>, item: Item) {
    items.retain(|one| !one.disabled || one.project.is_none() || one.project != item.project);
    items.push(item);
}

fn item(kind: ProjectType, title: String, version: &ProjectVersion) -> Result<Item> {
    let file = version.file()?;
    // O nome vem da rede e não pode apontar para outra pasta.
    if file.filename.contains('/') {
        return Err(Error::UnsafePath(file.filename.clone()));
    }
    let path = format!("{}/{}", kind.folder(), file.filename);
    safe_join(Path::new(""), &path)?;
    Ok(Item {
        kind,
        title,
        path,
        sha1: file.hashes.sha1.clone(),
        project: Some(version.project_id.clone()),
        version: Some(version.id.clone()),
        version_number: version.version_number.clone(),
        dependency: false,
        from_pack: false,
        disabled: false,
    })
}

fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other.at(path),
    }
}

fn open_zip(path: &Path) -> Result<zip::ZipArchive<fs::File>> {
    zip::ZipArchive::new(fs::File::open(path).at(path)?).map_err(|source| Error::Zip {
        path: path.to_owned(),
        source,
    })
}

fn read_index(archive: &Path) -> Result<PackIndex> {
    let mut zip = open_zip(archive)?;
    let entry = zip
        .by_name("modrinth.index.json")
        .map_err(|source| Error::Zip {
            path: archive.to_owned(),
            source,
        })?;
    serde_json::from_reader(entry).map_err(|source| Error::Json {
        origin: "modrinth.index.json".to_owned(),
        source,
    })
}

/// Arquivos soltos do modpack; `client-overrides` vence `overrides`.
fn read_overrides(archive: &Path, keep_options: bool) -> Result<Vec<(String, Vec<u8>)>> {
    let mut zip = open_zip(archive)?;
    let mut found: HashMap<String, (bool, Vec<u8>)> = HashMap::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|source| Error::Zip {
            path: archive.to_owned(),
            source,
        })?;
        if entry.is_dir() || entry.is_symlink() {
            continue;
        }
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let name = name.to_string_lossy().into_owned();
        let (client, path) = if let Some(path) = name.strip_prefix("client-overrides/") {
            (true, path)
        } else if let Some(path) = name.strip_prefix("overrides/") {
            (false, path)
        } else {
            continue;
        };
        if keep_options && path == "options.txt" {
            continue;
        }
        if found
            .get(path)
            .is_some_and(|(from_client, _)| *from_client && !client)
        {
            continue;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).at(archive)?;
        found.insert(path.to_owned(), (client, bytes));
    }
    Ok(found
        .into_iter()
        .map(|(path, (_, bytes))| (path, bytes))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loaders::Kind;
    use std::{io::Write, os::unix::fs::MetadataExt};

    struct Setup {
        _dir: tempfile::TempDir,
        content: Content,
        id: String,
        game: PathBuf,
    }

    fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        let instances = Instances::new(dir.path().join("instances"));
        let loader = Loader {
            kind: Kind::Fabric,
            version: "1".into(),
        };
        let id = instances
            .create("A", "1.21.1", Some(loader), &GameConfig::default())
            .unwrap()
            .id;
        let game = instances.game_dir(&id).unwrap();
        Setup {
            content: Content::new(&paths, Downloader::new().unwrap(), instances),
            _dir: dir,
            id,
            game,
        }
    }

    impl Setup {
        /// Coloca um arquivo no armazenamento e devolve o item dele.
        fn item(&self, path: &str, text: &str, hash: char) -> Item {
            let sha1 = hash.to_string().repeat(40);
            files::write(&self.content.stored(&sha1).unwrap(), text.as_bytes()).unwrap();
            Item {
                kind: ProjectType::Mod,
                title: path.into(),
                path: path.into(),
                sha1,
                project: None,
                version: None,
                version_number: String::new(),
                dependency: false,
                from_pack: true,
                disabled: false,
            }
        }

        fn commit(&self, items: Vec<Item>, version: &str, pack: Option<&Path>) {
            let mut instance = self.content.instances.get(&self.id).unwrap();
            instance.version = version.into();
            let old = self.content.state(&self.id).unwrap();
            let new = State { pack: None, items };
            let change = Change {
                archive: pack.map(Path::to_owned),
                ..Change::default()
            };
            self.content
                .commit_now(&instance, old, &new, change)
                .unwrap();
        }

        fn read(&self, path: &str) -> Option<String> {
            fs::read_to_string(self.game.join(path)).ok()
        }
    }

    fn pack(dir: &Path, entries: &[(&str, &str)]) -> PathBuf {
        let path = dir.join("p.mrpack");
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for (name, text) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    #[test]
    fn update_and_undo_restore_everything() {
        let s = setup();
        s.commit(
            vec![
                s.item("mods/a-1.jar", "a1", 'a'),
                s.item("mods/b.jar", "b", 'b'),
            ],
            "1.21.1",
            None,
        );
        files::write(&s.game.join("config/x.toml"), b"meu").unwrap();
        files::write(&s.game.join("options.txt"), b"minhas").unwrap();
        files::write(&s.game.join("saves/m/level.dat"), b"mundo").unwrap();

        let archive = pack(
            s._dir.path(),
            &[
                ("overrides/config/x.toml", "do pack"),
                ("client-overrides/config/novo.toml", "cliente"),
                ("overrides/config/novo.toml", "comum"),
                ("overrides/options.txt", "do pack"),
                ("overrides/../../fora.txt", "x"),
            ],
        );
        s.commit(
            vec![
                s.item("mods/a-2.jar", "a2", 'c'),
                s.item("mods/b.jar", "b", 'b'),
            ],
            "1.21.4",
            Some(&archive),
        );
        assert_eq!(s.read("mods/a-1.jar"), None);
        assert_eq!(s.read("mods/a-2.jar").as_deref(), Some("a2"));
        assert_eq!(s.read("config/x.toml").as_deref(), Some("do pack"));
        assert_eq!(s.read("config/novo.toml").as_deref(), Some("cliente"));
        assert_eq!(s.read("options.txt").as_deref(), Some("minhas"));
        assert!(!s._dir.path().join("instances/fora.txt").exists());

        s.content.undo(&s.id).unwrap();
        assert_eq!(s.read("mods/a-1.jar").as_deref(), Some("a1"));
        assert_eq!(s.read("mods/a-2.jar"), None);
        assert_eq!(s.read("mods/b.jar").as_deref(), Some("b"));
        assert_eq!(s.read("config/x.toml").as_deref(), Some("meu"));
        assert_eq!(s.read("config/novo.toml"), None);
        assert_eq!(s.read("saves/m/level.dat").as_deref(), Some("mundo"));
        assert_eq!(s.content.instances.get(&s.id).unwrap().version, "1.21.1");

        s.content.undo(&s.id).unwrap();
        assert_eq!(s.read("mods/a-1.jar"), None);
        assert!(!s.content.can_undo(&s.id).unwrap());
    }

    #[test]
    fn a_trial_ends_when_the_game_opens_and_undo_restores_options() {
        let s = setup();
        files::write(&s.game.join("options.txt"), b"fov:0.5\nrenderDistance:12\n").unwrap();
        let mut instance = s.content.instances.get(&s.id).unwrap();
        instance.performance = Some(Level::Fast);
        let change = Change {
            trial: true,
            options: vec![
                ("renderDistance".into(), Some("8".into())),
                ("particles".into(), Some("2".into())),
            ],
            ..Change::default()
        };
        let new = State {
            pack: None,
            items: vec![s.item("mods/a.jar", "a", 'a')],
        };
        s.content
            .commit_now(&instance, State::default(), &new, change)
            .unwrap();
        assert_eq!(
            s.read("options.txt").as_deref(),
            Some("fov:0.5\nrenderDistance:8\nparticles:2\n")
        );
        assert_eq!(
            s.content.on_trial(&s.id).unwrap().as_deref(),
            Some("1.21.1")
        );
        s.content.settle(&s.id).unwrap();
        assert_eq!(s.content.on_trial(&s.id).unwrap(), None);

        // O que a pessoa mudou depois continua.
        files::write(
            &s.game.join("options.txt"),
            b"fov:0.9\nrenderDistance:8\nparticles:2\n",
        )
        .unwrap();
        s.content.undo(&s.id).unwrap();
        assert_eq!(
            s.read("options.txt").as_deref(),
            Some("fov:0.9\nrenderDistance:12\n")
        );
        assert_eq!(s.read("mods/a.jar"), None);
        assert_eq!(s.content.instances.get(&s.id).unwrap().performance, None);
    }

    #[test]
    fn files_are_shared_and_user_files_survive() {
        let s = setup();
        files::write(&s.game.join("mods/a.jar"), b"manual").unwrap();
        s.commit(vec![s.item("mods/a.jar", "baixado", 'a')], "1.21.1", None);
        assert_eq!(s.read("mods/a.jar").as_deref(), Some("baixado"));
        assert_eq!(fs::metadata(s.game.join("mods/a.jar")).unwrap().nlink(), 2);
        s.content.undo(&s.id).unwrap();
        assert_eq!(s.read("mods/a.jar").as_deref(), Some("manual"));
        // Restaurar não pode escrever por cima do arquivo compartilhado.
        let stored = s.content.stored(&"a".repeat(40)).unwrap();
        assert_eq!(fs::read_to_string(stored).unwrap(), "baixado");
    }

    #[tokio::test]
    async fn waiting_mods_enter_on_close_and_modpack_mods_stay() {
        let s = setup();
        let mut mine = s.item("mods/meu.jar", "meu", 'b');
        mine.from_pack = false;
        s.commit(
            vec![s.item("mods/pack.jar", "p", 'a'), mine],
            "1.21.1",
            None,
        );
        let refused = |result| matches!(result, Err(Error::PackItem));
        assert!(refused(s.content.remove(&s.id, "mods/pack.jar").await));
        assert!(refused(
            s.content.remove_running(&s.id, "mods/pack.jar").await
        ));

        s.content
            .remove_running(&s.id, "mods/meu.jar")
            .await
            .unwrap();
        // Com o jogo aberto, nada muda na pasta.
        assert_eq!(s.read("mods/meu.jar").as_deref(), Some("meu"));
        assert_eq!(s.content.pending(&s.id).unwrap().remove, ["mods/meu.jar"]);
        assert!(s.content.apply_pending(&s.id).await.unwrap());
        assert_eq!(s.read("mods/meu.jar"), None);
        assert_eq!(s.read("mods/pack.jar").as_deref(), Some("p"));
        assert!(!s.content.apply_pending(&s.id).await.unwrap());
        // Se o jogo não abrir, volta como estava.
        assert!(s.content.on_trial(&s.id).unwrap().is_some());
        s.content.undo(&s.id).unwrap();
        assert_eq!(s.read("mods/meu.jar").as_deref(), Some("meu"));
    }

    #[tokio::test]
    async fn disabled_mods_leave_the_folder_and_come_back() {
        let s = setup();
        let mut mine = s.item("mods/meu.jar", "meu", 'b');
        mine.from_pack = false;
        s.commit(
            vec![s.item("mods/pack.jar", "p", 'a'), mine],
            "1.21.1",
            None,
        );
        let (id, path) = (s.id.as_str(), "mods/meu.jar");
        let pack = s.content.set_enabled(id, "mods/pack.jar", false).await;
        assert!(matches!(pack, Err(Error::PackItem)));

        s.content.set_enabled(id, path, false).await.unwrap();
        assert_eq!(s.read(path), None);
        assert_eq!(s.content.state(id).unwrap().items.len(), 2);
        // Se o jogo não abrir sem ele, volta sozinho.
        assert!(s.content.on_trial(id).unwrap().is_some());
        s.content.undo(id).unwrap();
        assert_eq!(s.read(path).as_deref(), Some("meu"));

        // Com o jogo aberto, espera ele fechar; voltar atrás cancela.
        let waiting = || s.content.pending(id).unwrap().switch.len();
        s.content.switch_running(id, path, false).unwrap();
        assert_eq!((waiting(), s.read(path).as_deref()), (1, Some("meu")));
        s.content.switch_running(id, path, true).unwrap();
        assert_eq!(waiting(), 0);
        s.content.switch_running(id, path, false).unwrap();
        assert!(s.content.apply_pending(id).await.unwrap());
        assert_eq!(s.read(path), None);

        s.content.set_enabled(id, path, true).await.unwrap();
        assert_eq!(s.read(path).as_deref(), Some("meu"));
        s.content.undo(id).unwrap();
        assert_eq!(s.read(path), None);
    }
}
