//! Instâncias que acompanham um modpack compartilhado.
//!
//! O que vem dele fica marcado como item de modpack, que só o dono altera. O
//! que a pessoa instalou por conta própria continua.

use std::{collections::HashMap, fs, path::PathBuf};

use super::{Change, Changes, Content, Item, Report, State, item, share::CONTENT};
use crate::{
    Error, Result,
    config::GameConfig,
    error::IoContext,
    files,
    friends::{Due, Friends, Invited, Manifest, SharedFile, digest},
    install::blocking,
    instances::Instance,
    loaders::Loader,
    modrinth::{ProjectType, Target},
};

impl Content {
    /// Resumo do conteúdo que muda a cada alteração, sem ler os arquivos.
    pub async fn shared_print(&self, id: &str) -> Result<String> {
        let instance = self.instances.get(id)?;
        let state = self.state(id)?;
        let dir = self.instances.game_dir(id)?;
        blocking(move || {
            let mut paths = Vec::new();
            for folder in CONTENT {
                super::share::walk(&dir, folder, &mut paths)?;
            }
            let mut text = format!(
                "{:?}{:?}{:?}",
                instance.version, instance.loader, state.pack
            );
            for path in paths {
                let data = fs::metadata(dir.join(&path)).at(&dir)?;
                text.push_str(&format!("{path}{}{:?}", data.len(), data.modified().ok()));
            }
            Ok(digest(&text))
        })
        .await
    }

    /// Envia o conteúdo da instância aos participantes, se ele mudou.
    pub async fn publish(&self, friends: &Friends, id: &str) -> Result<bool> {
        let print = self.shared_print(id).await?;
        let dir = self.instances.game_dir(id)?;
        let (code, left) = self.describe(id).await?;
        let (mut files, mut left_out) = (Vec::new(), Vec::new());
        for file in left {
            let name = file.path.rsplit('/').next().unwrap_or_default().to_owned();
            let path = dir.join(&file.path);
            let shared = SharedFile {
                name: name.clone(),
                sha1: file.sha1,
                size: file.size,
            };
            if file.path == format!("mods/{name}") && shared.valid() {
                files.push((shared, path));
            } else {
                left_out.push(name);
            }
        }
        friends.publish(id, print, code.code, files, left_out).await
    }

    /// Cria a instância de quem aceitou um convite.
    pub async fn join_shared(
        &self,
        friends: &Friends,
        invited: Invited,
        approved: &[String],
        config: &GameConfig,
        report: Report<'_>,
    ) -> Result<Instance> {
        let manifest = &invited.manifest;
        if manifest
            .files
            .iter()
            .any(|file| !approved.contains(&file.sha1))
        {
            return Err(Error::ShareCode(
                "o modpack mudou; confira a lista de mods novamente",
            ));
        }
        let mut ready = self.assemble(&manifest.code, report).await?;
        let paths = self
            .direct_files(friends, Some(&invited), manifest, approved)
            .await?;
        lock(&mut ready.state, manifest, &paths);
        let mut instance = self.instances.create(
            &ready.name,
            &ready.target.minecraft,
            ready.target.loader,
            config,
        )?;
        instance.follows = true;
        self.instances.save(&instance)?;
        self.fill(&instance, ready.state, ready.archive).await?;
        friends.follow(invited, &instance.id, approved.to_vec(), paths)?;
        self.instances.get(&instance.id)
    }

    /// Instala uma versão recebida. Devolve o que mudou na instância.
    pub async fn apply_shared(
        &self,
        friends: &Friends,
        due: &Due,
        report: Report<'_>,
    ) -> Result<Option<Changes>> {
        let (id, manifest) = (&due.instance, &due.manifest);
        if manifest.closed {
            self.release(id, &friends.pack_files(id)).await?;
            friends.ended(id)?;
            return Ok(None);
        }
        let mut instance = self.instances.get(id)?;
        let old = self.state(id)?;
        let mut ready = self.assemble(&manifest.code, report).await?;
        let paths = self
            .direct_files(friends, None, manifest, &due.approved)
            .await?;
        lock(&mut ready.state, manifest, &paths);
        let kind = |loader: &Option<Loader>| loader.as_ref().map(|loader| loader.kind);
        let moved = instance.version != ready.target.minecraft
            || kind(&instance.loader) != kind(&ready.target.loader);
        let mut new = ready.state;
        let target = ready.target;
        let own = own_items(&old, &new);
        let own = if moved {
            self.carry(own, &target, report).await?
        } else {
            own
        };
        new.items.extend(own);
        let same_pack = old.pack.as_ref().map(|pack| &pack.version)
            == new.pack.as_ref().map(|pack| &pack.version);
        let changed = !same_content(&old, &new) || moved || instance.loader != target.loader;
        let changes = changed.then(|| {
            let game = (moved || instance.loader != target.loader).then(|| match &target.loader {
                Some(one) => format!(
                    "Minecraft {}, {} {}",
                    target.minecraft,
                    one.kind.name(),
                    one.version
                ),
                None => format!("Minecraft {}", target.minecraft),
            });
            Changes::between(&old, &new, game)
        });
        if let Some(changes) = &changes {
            instance.version = target.minecraft;
            instance.loader = target.loader;
            let change = Change {
                // As configurações do modpack só voltam a valer com ele novo.
                archive: ready.archive.filter(|_| !same_pack),
                trial: true,
                ..Change::default()
            };
            self.commit(instance, old, new, change).await?;
            self.record_changes(id, changes)?;
        }
        friends.applied(due, paths)?;
        Ok(changes)
    }

    /// Recebe os arquivos aprovados que ainda faltam. Os que ninguém online tem
    /// ficam para depois.
    async fn direct_files(
        &self,
        friends: &Friends,
        invited: Option<&Invited>,
        manifest: &Manifest,
        approved: &[String],
    ) -> Result<HashMap<String, PathBuf>> {
        let mut paths = HashMap::new();
        for file in &manifest.files {
            if !approved.contains(&file.sha1) {
                continue;
            }
            let path = self.stored(&file.sha1)?;
            let pack = &manifest.pack;
            if path.exists()
                || friends
                    .receive_pack(invited, pack, file, &path)
                    .await
                    .is_ok()
            {
                paths.insert(file.sha1.clone(), path);
            }
        }
        Ok(paths)
    }

    /// Leva os itens da pessoa para outra versão do jogo. Os que ainda não
    /// existem nela ficam desativados, em vez de impedir o jogo de abrir.
    async fn carry(
        &self,
        mut own: Vec<Item>,
        target: &Target,
        report: Report<'_>,
    ) -> Result<Vec<Item>> {
        let mut jobs = Vec::new();
        for entry in own.iter_mut().filter(|one| one.kind == ProjectType::Mod) {
            let best = match &entry.project {
                Some(project) => {
                    let found = self.api.best_version(project, entry.kind, Some(target));
                    match found.await {
                        Err(Error::NoCompatibleVersion(_)) => None,
                        other => Some(other?),
                    }
                }
                None => None,
            };
            let Some(best) = best else {
                entry.disabled = true;
                continue;
            };
            jobs.push(self.job(&best)?);
            let (dependency, disabled) = (entry.dependency, entry.disabled);
            *entry = item(entry.kind, entry.title.clone(), &best)?;
            entry.dependency = dependency;
            entry.disabled = disabled;
        }
        self.downloader
            .all(&jobs, crate::download::Check::Size, report)
            .await?;
        Ok(own)
    }

    /// A instância deixa de acompanhar o modpack, e tudo nela pode ser mudado.
    /// `direct` são os arquivos de fora do Modrinth.
    pub async fn release(&self, id: &str, direct: &[String]) -> Result<()> {
        let mut state = self.state(id)?;
        let has_pack = state.pack.is_some();
        for item in &mut state.items {
            // O que é do modpack do Modrinth continua preso a ele.
            if !has_pack || item.project.is_some() || direct.contains(&item.sha1) {
                item.from_pack = false;
            }
        }
        files::write_json(&self.instances.dir(id)?.join("content.json"), &state)?;
        // Desfazer traria de volta itens presos a um modpack que não existe.
        for entry in self.history(id)? {
            fs::remove_dir_all(&entry).at(&entry)?;
        }
        let mut instance = self.instances.get(id)?;
        instance.follows = false;
        self.instances.save(&instance)
    }
}

/// Marca tudo como parte do modpack e junta os arquivos recebidos direto.
fn lock(state: &mut State, manifest: &Manifest, paths: &HashMap<String, PathBuf>) {
    for file in &manifest.files {
        let path = format!("mods/{}", file.name);
        if paths.contains_key(&file.sha1) && state.items.iter().all(|one| one.path != path) {
            state.items.push(Item {
                kind: ProjectType::Mod,
                title: file.name.trim_end_matches(".jar").to_owned(),
                path,
                sha1: file.sha1.to_lowercase(),
                project: None,
                version: None,
                version_number: String::new(),
                dependency: false,
                from_pack: true,
                disabled: false,
            });
        }
    }
    for item in &mut state.items {
        item.from_pack = true;
    }
}

/// O que a pessoa instalou por conta própria e o modpack novo não traz.
fn own_items(old: &State, new: &State) -> Vec<Item> {
    let twin = |item: &Item| {
        new.items.iter().any(|one| {
            one.path == item.path || one.project.is_some() && one.project == item.project
        })
    };
    let own = old.items.iter().filter(|item| !item.from_pack);
    own.filter(|item| !twin(item)).cloned().collect()
}

/// A ordem dos itens não importa.
fn same_content(old: &State, new: &State) -> bool {
    old.pack == new.pack
        && old.items.len() == new.items.len()
        && new.items.iter().all(|item| old.items.contains(item))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str, project: Option<&str>, from_pack: bool) -> Item {
        Item {
            kind: ProjectType::Mod,
            title: path.into(),
            path: path.into(),
            sha1: digest(path),
            project: project.map(str::to_owned),
            version: None,
            version_number: String::new(),
            dependency: false,
            from_pack,
            disabled: false,
        }
    }

    fn state(items: Vec<Item>) -> State {
        State { pack: None, items }
    }

    #[test]
    fn keeps_only_what_the_person_added() {
        let old = state(vec![
            item("mods/saiu.jar", Some("a"), true),
            item("mods/meu.jar", Some("b"), false),
            item("mods/agora-e-do-pack-1.jar", Some("c"), false),
            item("mods/solto.jar", None, false),
        ]);
        let new = state(vec![
            item("mods/novo.jar", Some("d"), true),
            item("mods/agora-e-do-pack-2.jar", Some("c"), true),
        ]);
        let own: Vec<_> = own_items(&old, &new).into_iter().map(|i| i.path).collect();
        assert_eq!(own, ["mods/meu.jar", "mods/solto.jar"]);
    }

    #[test]
    fn only_received_files_enter() {
        let file = |name: &str| SharedFile {
            name: name.into(),
            sha1: digest(name),
            size: 1,
        };
        let manifest = Manifest {
            pack: String::new(),
            revision: 1,
            code: String::new(),
            files: vec![file("a.jar"), file("b.jar")],
            closed: false,
        };
        let mut content = state(vec![item("mods/c.jar", Some("c"), false)]);
        let paths = [(digest("b.jar"), PathBuf::from("b"))].into();
        lock(&mut content, &manifest, &paths);
        assert!(content.items.iter().all(|item| item.from_pack));
        let names: Vec<_> = content
            .items
            .iter()
            .map(|item| item.path.as_str())
            .collect();
        assert_eq!(names, ["mods/c.jar", "mods/b.jar"]);
    }
}
