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

use serde::{Deserialize, Serialize};

use crate::{
    Error, Result,
    config::GameConfig,
    download::{Check, Downloader, Job, Progress},
    error::IoContext,
    files,
    install::{blocking, link_or_copy},
    instances::{Instance, Instances},
    loaders::Loader,
    modrinth::{Modrinth, PackIndex, ProjectType, ProjectVersion, Target},
    paths::{Paths, safe_join},
};

mod share;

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
        let installed: HashSet<String> =
            old.items.iter().filter_map(|i| i.project.clone()).collect();
        let selected = self
            .api
            .resolve(project, &target(&instance), &installed)
            .await?;
        let mut jobs = Vec::new();
        let mut new = old.clone();
        for choice in selected {
            let previous = new
                .items
                .iter()
                .position(|i| i.project.as_ref() == Some(&choice.version.project_id));
            let mut item = item(choice.kind, choice.title, &choice.version)?;
            item.dependency = choice.dependency;
            jobs.push(self.job(&choice.version)?);
            match previous {
                Some(index) => new.items[index] = item,
                None => new.items.push(item),
            }
        }
        self.downloader.all(&jobs, Check::Size, report).await?;
        self.commit(instance, old, new, None).await
    }

    pub async fn remove(&self, id: &str, path: &str) -> Result<()> {
        let instance = self.instances.get(id)?;
        let old = self.state(id)?;
        let mut new = old.clone();
        new.items.retain(|item| item.path != path);
        self.commit(instance, old, new, None).await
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

    /// Atualiza o modpack ou, sem ele, cada item. Devolve quantos mudaram.
    pub async fn update(&self, id: &str, report: Report<'_>) -> Result<usize> {
        let mut instance = self.instances.get(id)?;
        let old = self.state(id)?;
        let mut new = old.clone();
        let mut archive = None;
        if let Some(pack) = &old.pack {
            let best = self
                .api
                .best_version(&pack.project, ProjectType::Modpack, None)
                .await?;
            if best.id != pack.version {
                let loaded = self.load_pack(best, pack.title.clone(), report).await?;
                instance.version = loaded.target.minecraft;
                instance.loader = loaded.target.loader;
                new.items.retain(|item| !item.from_pack);
                new.items.extend(loaded.items);
                new.pack = Some(loaded.pack);
                archive = Some(loaded.archive);
            }
        }
        let target = target(&instance);
        let mut jobs = Vec::new();
        // Os itens do modpack ficam na versão que ele escolheu.
        for entry in new.items.iter_mut().filter(|item| !item.from_pack) {
            let Some(project) = &entry.project else {
                continue;
            };
            let best = match self
                .api
                .best_version(project, entry.kind, Some(&target))
                .await
            {
                Err(Error::NoCompatibleVersion(_)) => continue,
                other => other?,
            };
            if entry.version.as_ref() != Some(&best.id) {
                jobs.push(self.job(&best)?);
                let dependency = entry.dependency;
                *entry = item(entry.kind, entry.title.clone(), &best)?;
                entry.dependency = dependency;
            }
        }
        if new == old {
            return Ok(0);
        }
        let changed = new.items.iter().filter(|i| !old.items.contains(i)).count();
        self.downloader.all(&jobs, Check::Size, report).await?;
        self.commit(instance, old, new, archive).await?;
        Ok(changed.max(1))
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
        self.fill(&instance, state, loaded.archive).await?;
        Ok(instance)
    }

    /// Põe o primeiro conteúdo em uma instância recém-criada.
    async fn fill(&self, instance: &Instance, state: State, archive: PathBuf) -> Result<()> {
        self.commit(instance.clone(), State::default(), state, Some(archive))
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
        pack: Option<PathBuf>,
    ) -> Result<()> {
        let this = self.clone();
        blocking(move || this.commit_now(&instance, old, &new, pack.as_deref())).await
    }

    fn commit_now(
        &self,
        instance: &Instance,
        old: State,
        new: &State,
        pack: Option<&Path>,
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
            .map(|item| (item.path.as_str(), item.sha1.as_str()))
            .collect();
        let wanted: HashMap<&str, &str> = new
            .items
            .iter()
            .map(|item| (item.path.as_str(), item.sha1.as_str()))
            .collect();
        let links: Vec<_> = wanted
            .iter()
            .filter(|(path, sha1)| managed.get(*path) != Some(*sha1))
            .collect();
        // Quem já jogou tem suas próprias opções; o modpack não as troca.
        let keep_options = game_dir.join("options.txt").exists();
        let overrides = match pack {
            Some(pack) => read_overrides(pack, keep_options)?,
            None => Vec::new(),
        };

        // O registro para desfazer vem antes de qualquer alteração.
        let mut snapshot = Snapshot {
            version: before.version,
            loader: before.loader,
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
        files::write_json(&dir.join("content.json"), new)?;
        let mut saved = self.instances.get(&instance.id)?;
        saved.version.clone_from(&instance.version);
        saved.loader.clone_from(&instance.loader);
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
        let path = entry.join("snapshot.json");
        let snapshot: Snapshot =
            serde_json::from_slice(&fs::read(&path).at(&path)?).map_err(|source| Error::Json {
                origin: path.display().to_string(),
                source,
            })?;
        let game_dir = self.instances.game_dir(id)?;
        let current = self.state(id)?;
        for item in &current.items {
            if !snapshot
                .state
                .items
                .iter()
                .any(|i| i.path == item.path && i.sha1 == item.sha1)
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
            if !safe_join(&game_dir, &item.path)?.exists() {
                self.link(&game_dir, &item.path, &item.sha1)?;
            }
        }
        let dir = self.instances.dir(id)?;
        files::write_json(&dir.join("content.json"), &snapshot.state)?;
        let mut instance = self.instances.get(id)?;
        instance.version = snapshot.version;
        instance.loader = snapshot.loader;
        self.instances.save(&instance)?;
        fs::remove_dir_all(&entry).at(&entry)
    }

    fn link(&self, game_dir: &Path, path: &str, sha1: &str) -> Result<()> {
        let target = safe_join(game_dir, path)?;
        remove_file(&target)?;
        link_or_copy(&self.stored(sha1)?, &target)
    }
}

fn target(instance: &Instance) -> Target {
    Target {
        minecraft: instance.version.clone(),
        loader: instance.loader.clone(),
    }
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
            }
        }

        fn commit(&self, items: Vec<Item>, version: &str, pack: Option<&Path>) {
            let mut instance = self.content.instances.get(&self.id).unwrap();
            instance.version = version.into();
            let old = self.content.state(&self.id).unwrap();
            let new = State { pack: None, items };
            self.content.commit_now(&instance, old, &new, pack).unwrap();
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
}
