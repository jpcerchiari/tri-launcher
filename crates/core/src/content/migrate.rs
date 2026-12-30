//! Leva uma instância para outra versão do Minecraft, em uma cópia.
//!
//! A original não muda, porque um mundo aberto em um Minecraft mais novo não
//! volta para o antigo.

use std::{
    collections::{HashMap, HashSet},
    fs,
};

use serde::Serialize;

use super::{
    Change, Content, Item, Pack, Report, State, item, put,
    share::{LocalFile, scan},
};
use crate::{
    Error, Result,
    download::Check,
    error::IoContext,
    install::blocking,
    instances::Instance,
    loaders::{self, Loader},
    modrinth::{ProjectType, ProjectVersion, Target},
};

/// O que aconteceria com a instância em outra versão do Minecraft.
#[derive(Debug, Clone, Serialize)]
pub struct Migration {
    pub loader: Option<Loader>,
    /// O loader da instância ainda não existe para essa versão.
    pub loader_missing: bool,
    pub pack: Option<PackMove>,
    pub items: Vec<ItemMove>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PackMove {
    pub title: String,
    pub from: String,
    /// Versão que serve; sem ela, a instância não pode mudar.
    pub to: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemMove {
    pub title: String,
    pub kind: ProjectType,
    pub from: String,
    /// Sem uma versão que sirva, um mod entra desativado, e o resto fica como
    /// está.
    pub to: Option<String>,
}

struct Survey {
    instance: Instance,
    target: Target,
    loader_missing: bool,
    pack: Option<(Pack, Option<ProjectVersion>)>,
    /// Itens que não são do modpack, cada um com a versão nova.
    items: Vec<(Item, Option<ProjectVersion>)>,
    /// Mods na pasta que o launcher não instalou, e os do modpack antigo.
    loose: Vec<LocalFile>,
}

impl Content {
    pub async fn migration(&self, id: &str, minecraft: &str) -> Result<Migration> {
        let survey = self.survey(id, minecraft).await?;
        Ok(Migration {
            loader: survey.target.loader,
            loader_missing: survey.loader_missing,
            pack: survey.pack.map(|(pack, best)| PackMove {
                title: pack.title,
                from: pack.version_number,
                to: best.map(|version| version.version_number),
            }),
            items: survey
                .items
                .into_iter()
                .map(|(item, best)| ItemMove {
                    title: item.title,
                    kind: item.kind,
                    from: item.version_number,
                    to: best.map(|version| version.version_number),
                })
                .collect(),
        })
    }

    /// Cria a cópia em outra versão do Minecraft. Tudo é baixado antes, para
    /// uma falha de rede não deixar uma cópia pela metade.
    pub async fn migrate(&self, id: &str, minecraft: &str, report: Report<'_>) -> Result<Instance> {
        let survey = self.survey(id, minecraft).await?;
        if survey.loader_missing {
            return Err(Error::NoCompatibleVersion("O loader".into()));
        }
        let mut target = survey.target;
        let mut new = State::default();
        let mut change = Change::default();
        if let Some((pack, best)) = survey.pack {
            let best = best.ok_or_else(|| Error::NoCompatibleVersion(pack.title.clone()))?;
            let loaded = self.load_pack(best, pack.title, report).await?;
            target = loaded.target;
            new.items = loaded.items;
            new.pack = Some(loaded.pack);
            change.archive = Some(loaded.archive);
        }
        let (mut jobs, mut needed) = (Vec::new(), Vec::new());
        for (mut entry, best) in survey.items {
            match best {
                Some(best) => {
                    jobs.push(self.job(&best)?);
                    let mut moved = item(entry.kind, entry.title, &best)?;
                    moved.dependency = entry.dependency;
                    moved.disabled = entry.disabled;
                    if !moved.disabled {
                        needed.extend(best.requires());
                    }
                    entry = moved;
                }
                None => entry.disabled |= entry.kind == ProjectType::Mod,
            }
            // O modpack novo pode já trazer este arquivo.
            if new.items.iter().all(|one| one.path != entry.path) {
                new.items.push(entry);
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
        self.downloader.all(&jobs, Check::Size, report).await?;

        let (this, id, loose) = (self.clone(), id.to_owned(), survey.loose);
        let name = new_name(&survey.instance.name, &survey.instance.version, minecraft);
        let mut copy = blocking(move || {
            let mut copy = this.instances.duplicate(&id)?;
            copy.name = name;
            copy.follows = false;
            copy.origin = None;
            this.instances.save(&copy)?;
            if let Err(e) = this.store_loose(&copy.id, &loose) {
                // Acabou de ser criada aqui; a original está intacta.
                let _ = fs::remove_dir_all(this.instances.dir(&copy.id)?);
                return Err(e);
            }
            Ok(copy)
        })
        .await?;
        let old = self.state(&copy.id)?;
        copy.version = target.minecraft;
        copy.loader = target.loader;
        let copied = copy.id.clone();
        if let Err(e) = self.commit(copy, old, new, change).await {
            let _ = fs::remove_dir_all(self.instances.dir(&copied)?);
            return Err(e);
        }
        // Desfazer levaria a cópia à versão antiga, que continua na original.
        for entry in self.history(&copied)? {
            fs::remove_dir_all(&entry).at(&entry)?;
        }
        self.instances.get(&copied)
    }

    /// Tira da pasta os mods soltos, guardando-os para poderem ser reativados.
    fn store_loose(&self, id: &str, loose: &[LocalFile]) -> Result<()> {
        let dir = self.instances.game_dir(id)?;
        for file in loose {
            let path = dir.join(&file.path);
            let stored = self.stored(&file.sha1)?;
            if !stored.exists() {
                if let Some(parent) = stored.parent() {
                    fs::create_dir_all(parent).at(parent)?;
                }
                fs::copy(&path, &stored).at(&path)?;
            }
            super::remove_file(&path)?;
        }
        Ok(())
    }

    async fn survey(&self, id: &str, minecraft: &str) -> Result<Survey> {
        let instance = self.instances.get(id)?;
        let state = self.state(id)?;
        let mut target = Target {
            minecraft: minecraft.to_owned(),
            loader: None,
        };
        let mut loader_missing = false;
        if let Some(old) = &instance.loader {
            let found = loaders::versions(&self.downloader, old.kind, minecraft).await?;
            target.loader = found
                .iter()
                .find(|version| version.stable)
                .or(found.first())
                .map(|version| Loader {
                    kind: old.kind,
                    version: version.version.clone(),
                });
            loader_missing = target.loader.is_none();
        }

        let dir = self.instances.game_dir(id)?;
        let files = blocking(move || scan(&dir, &["mods"])).await?;
        let managed: HashSet<&str> = state.items.iter().map(|item| item.path.as_str()).collect();
        let loose: Vec<LocalFile> = files
            .into_iter()
            .filter(|file| file.path.ends_with(".jar") && !managed.contains(file.path.as_str()))
            .collect();
        // O que o modpack antigo trouxe solto sai com ele.
        let from_pack: HashSet<(String, String)> = match &state.pack {
            Some(pack) => self.loose_files(pack).await?.into_iter().collect(),
            None => HashSet::new(),
        };
        let mut items: Vec<Item> = state
            .items
            .iter()
            .filter(|item| !item.from_pack || state.pack.is_none())
            .cloned()
            .collect();
        items.extend(
            loose
                .iter()
                .filter(|file| !from_pack.contains(&(file.path.clone(), file.sha1.clone())))
                .map(loose_item),
        );
        for item in &mut items {
            item.from_pack = false;
        }
        self.name_unknown(&mut items).await?;

        let pack = match state.pack {
            Some(pack) => {
                let best = self
                    .compatible(&pack.project, ProjectType::Modpack, &target)
                    .await?;
                // O modpack pode existir ali só para outro loader.
                let kind = target.loader.as_ref().map(|loader| loader.kind.as_str());
                let best = best.filter(|one| {
                    kind.is_none_or(|kind| {
                        one.loaders.is_empty() || one.loaders.iter().any(|one| one == kind)
                    })
                });
                Some((pack, best))
            }
            None => None,
        };
        let mut latest = HashMap::new();
        if !loader_missing {
            for kind in [
                ProjectType::Mod,
                ProjectType::ResourcePack,
                ProjectType::Shader,
            ] {
                let hashes: Vec<String> = items
                    .iter()
                    .filter(|item| item.kind == kind && item.project.is_some())
                    .map(|item| item.sha1.clone())
                    .collect();
                latest.extend(self.api.latest(&hashes, kind, &target).await?);
            }
        }
        let mut chosen = Vec::new();
        for item in items {
            let best = match latest.remove(&item.sha1) {
                // A busca em lote inclui versões de teste.
                Some(one) if one.version_type != "release" => {
                    self.compatible(&one.project_id, item.kind, &target).await?
                }
                other => other,
            };
            chosen.push((item, best));
        }
        chosen.sort_by_key(|(item, _)| item.title.to_lowercase());
        Ok(Survey {
            instance,
            target,
            loader_missing,
            pack,
            items: chosen,
            loose,
        })
    }

    async fn compatible(
        &self,
        project: &str,
        kind: ProjectType,
        target: &Target,
    ) -> Result<Option<ProjectVersion>> {
        match self.api.best_version(project, kind, Some(target)).await {
            Ok(best) => Ok(Some(best)),
            Err(Error::NoCompatibleVersion(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Descobre no Modrinth o projeto dos arquivos que chegaram sem ele.
    async fn name_unknown(&self, items: &mut [Item]) -> Result<()> {
        let unknown: Vec<String> = items
            .iter()
            .filter(|item| item.project.is_none())
            .map(|item| item.sha1.clone())
            .collect();
        let versions = self.api.versions_of(&unknown).await?;
        let ids: HashSet<&str> = versions.values().map(|v| v.project_id.as_str()).collect();
        let projects = self
            .api
            .projects(&ids.into_iter().collect::<Vec<_>>())
            .await?;
        for item in items.iter_mut().filter(|item| item.project.is_none()) {
            let Some(version) = versions.get(&item.sha1) else {
                continue;
            };
            item.project = Some(version.project_id.clone());
            item.version = Some(version.id.clone());
            item.version_number.clone_from(&version.version_number);
            if let Some(project) = projects.get(&version.project_id) {
                item.title.clone_from(&project.title);
            }
        }
        Ok(())
    }
}

fn loose_item(file: &LocalFile) -> Item {
    let name = file.path.rsplit('/').next().unwrap_or(&file.path);
    Item {
        kind: ProjectType::Mod,
        title: name.trim_end_matches(".jar").to_owned(),
        path: file.path.clone(),
        sha1: file.sha1.clone(),
        project: None,
        version: None,
        version_number: String::new(),
        dependency: false,
        from_pack: false,
        disabled: false,
    }
}

/// O nome da cópia diz a versão, sem repetir a antiga.
fn new_name(name: &str, old: &str, new: &str) -> String {
    let base = name
        .split_whitespace()
        .filter(|word| *word != old)
        .collect::<Vec<_>>()
        .join(" ");
    format!("{base} {new}").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_follows_the_version() {
        assert_eq!(new_name("Vila", "1.21.1", "1.21.4"), "Vila 1.21.4");
        assert_eq!(new_name("Vila 1.21.1", "1.21.1", "1.21.4"), "Vila 1.21.4");
        assert_eq!(new_name("1.21.1", "1.21.1", "26.1"), "26.1");
    }
}
