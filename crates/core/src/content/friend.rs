//! Instâncias que servem para entrar no mundo de um amigo.
//!
//! O amigo só informa o hash dos mods. O que está no Modrinth é baixado de lá;
//! o resto vem do computador dele, com a aprovação da pessoa.

use std::{collections::HashMap, path::PathBuf};

use serde::Serialize;
use sha1::{Digest, Sha1};

use super::{Change, Content, Item, Report, State, share::scan};
use crate::{
    Error, Result,
    config::GameConfig,
    download::{Check, Job, Progress},
    friends::{Friends, Hosted, SharedFile, World},
    install::blocking,
    instances::{Instance, Origin},
    modrinth::{ProjectType, ProjectVersion, allowed_url},
};

/// Instância da pessoa que pode entrar no mundo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub id: String,
    /// Tem os mesmos mods que o mundo.
    pub same: bool,
}

/// Como entrar no mundo de um amigo.
#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub world: World,
    /// A mais indicada primeiro.
    pub choices: Vec<Choice>,
    /// Cópia já feita desta instância, que seria atualizada.
    pub copied: Option<String>,
    pub mods: usize,
    /// Mods que não estão no Modrinth e viriam do computador do amigo.
    pub direct: Vec<String>,
}

/// Resumo de um conjunto de mods, igual para os mesmos arquivos.
pub fn print_of<'a>(hashes: impl Iterator<Item = &'a str>) -> String {
    let mut hashes: Vec<_> = hashes.map(str::to_lowercase).collect();
    hashes.sort();
    hashes.dedup();
    let digest = Sha1::digest(hashes.join("\n"));
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

impl Content {
    async fn mods(&self, id: &str) -> Result<Vec<(SharedFile, PathBuf)>> {
        let dir = self.instances.game_dir(id)?;
        blocking(move || {
            let files = scan(&dir, &["mods"])?.into_iter();
            Ok(files
                .filter_map(|file| {
                    // Os loaders só leem os mods soltos na pasta.
                    let name = file.path.strip_prefix("mods/")?.to_owned();
                    let loose = name.ends_with(".jar") && !name.contains('/');
                    let path = dir.join(&file.path);
                    let (sha1, size) = (file.sha1, file.size);
                    loose.then_some((SharedFile { name, sha1, size }, path))
                })
                .collect())
        })
        .await
    }

    /// O que mostrar aos amigos quando o mundo da instância abre.
    pub async fn hosted(&self, id: &str, port: u16) -> Result<Hosted> {
        let instance = self.instances.get(id)?;
        // Sem loader, o que houver na pasta de mods não é usado.
        let files = match instance.loader {
            Some(_) => self.mods(id).await?,
            None => Vec::new(),
        };
        Ok(Hosted {
            world: World {
                id: instance.id,
                name: instance.name,
                minecraft: instance.version,
                loader: instance.loader,
                mods: files.len(),
                print: print_of(files.iter().map(|(file, _)| file.sha1.as_str())),
            },
            port,
            files,
        })
    }

    /// Com o que dá para entrar no mundo do amigo.
    pub async fn entry(&self, friends: &Friends, friend: &str, world: World) -> Result<Entry> {
        let files = friends.files(friend).await?;
        let kind = |instance: &Instance| instance.loader.as_ref().map(|loader| loader.kind);
        let wanted = world.loader.as_ref().map(|loader| loader.kind);
        let mut found = Vec::new();
        let mut copied = None;
        for instance in self.instances.list()? {
            if instance
                .origin
                .as_ref()
                .is_some_and(|origin| origin.friend == friend && origin.instance == world.id)
            {
                copied = Some(instance.id.clone());
            }
            // Um mundo sem mods aceita quem usa mods só do próprio lado.
            if instance.version != world.minecraft || wanted.is_some() && kind(&instance) != wanted
            {
                continue;
            }
            let mods = match instance.loader {
                Some(_) => self.mods(&instance.id).await?,
                None => Vec::new(),
            };
            let same = print_of(mods.iter().map(|(file, _)| file.sha1.as_str())) == world.print;
            let ours = copied.as_ref() == Some(&instance.id);
            found.push((
                !same,
                !ours,
                std::cmp::Reverse(instance.last_played),
                instance.id,
            ));
        }
        found.sort();
        let known = self.known(&files).await?;
        Ok(Entry {
            choices: found
                .into_iter()
                .map(|(other, _, _, id)| Choice { id, same: !other })
                .collect(),
            copied,
            mods: files.len(),
            direct: files
                .iter()
                .filter(|file| !known.contains_key(&file.sha1))
                .map(|file| file.name.clone())
                .collect(),
            world,
        })
    }

    /// Endereço no Modrinth dos mods que estão lá.
    async fn known(&self, files: &[SharedFile]) -> Result<HashMap<String, String>> {
        let hashes: Vec<String> = files.iter().map(|file| file.sha1.clone()).collect();
        let found = self.api.versions_of(&hashes).await?;
        let url = |(sha1, version): (String, ProjectVersion)| {
            let mut files = version.files.into_iter();
            let url = files.find(|file| file.hashes.sha1 == sha1)?.url;
            allowed_url(&url).then_some((sha1, url))
        };
        Ok(found.into_iter().filter_map(url).collect())
    }

    /// Cria uma instância com os mods do amigo, ou atualiza a cópia anterior.
    /// `approved` são os mods que a pessoa aceitou receber direto dele.
    pub async fn copy_friend(
        &self,
        friends: &Friends,
        friend: &str,
        world: &World,
        approved: &[String],
        config: &GameConfig,
        report: Report<'_>,
    ) -> Result<Instance> {
        let files = friends.files(friend).await?;
        let known = self.known(&files).await?;
        let (mut jobs, mut direct, mut items) = (Vec::new(), Vec::new(), Vec::new());
        for file in &files {
            let path = self.stored(&file.sha1)?;
            match known.get(&file.sha1) {
                Some(url) => jobs.push(Job {
                    url: url.clone(),
                    path,
                    sha1: Some(file.sha1.clone()),
                    size: Some(file.size),
                }),
                None if approved.contains(&file.name) => direct.push((file, path)),
                // A lista mudou depois que a pessoa a viu.
                None => {
                    return Err(Error::Friends(
                        "os mods do amigo mudaram; confira a lista novamente",
                    ));
                }
            }
            items.push(Item {
                kind: ProjectType::Mod,
                title: file.name.trim_end_matches(".jar").to_owned(),
                path: format!("mods/{}", file.name),
                sha1: file.sha1.clone(),
                project: None,
                version: None,
                version_number: String::new(),
                dependency: false,
                from_pack: false,
                disabled: false,
            });
        }
        self.downloader.all(&jobs, Check::Size, report).await?;
        for (index, (file, path)) in direct.iter().enumerate() {
            if !path.exists() {
                friends.receive(friend, file, path).await?;
            }
            report(Progress {
                done_files: index as u64 + 1,
                total_files: direct.len() as u64,
                ..Progress::default()
            });
        }
        self.identify(&mut items).await?;

        let origin = Origin {
            friend: friend.to_owned(),
            instance: world.id.clone(),
            mods: items.iter().map(|item| item.sha1.clone()).collect(),
        };
        let copied = self.instances.list()?.into_iter().find(|instance| {
            let same = |one: &Origin| one.friend == friend && one.instance == world.id;
            instance.origin.as_ref().is_some_and(same)
        });
        let mut new = State { pack: None, items };
        if let Some(mut instance) = copied {
            let old = self.state(&instance.id)?;
            let before = instance.origin.take().unwrap_or_default().mods;
            // O que a pessoa pôs por conta própria continua.
            let kept: Vec<Item> = old
                .items
                .iter()
                .filter(|item| {
                    let twin = |one: &Item| {
                        one.path == item.path
                            || one.project.is_some() && one.project == item.project
                    };
                    !before.contains(&item.sha1) && !new.items.iter().any(twin)
                })
                .cloned()
                .collect();
            new.items.extend(kept);
            instance.version.clone_from(&world.minecraft);
            instance.loader.clone_from(&world.loader);
            let change = Change {
                trial: true,
                ..Change::default()
            };
            let id = instance.id.clone();
            if old != new || self.instances.get(&id)?.version != instance.version {
                self.commit(instance, old, new, change).await?;
            }
            let mut saved = self.instances.get(&id)?;
            saved.origin = Some(origin);
            self.instances.save(&saved)?;
            return Ok(saved);
        }
        let name = match world.name.as_str() {
            "" => &world.minecraft,
            name => name,
        };
        let mut instance =
            self.instances
                .create(name, &world.minecraft, world.loader.clone(), config)?;
        instance.origin = Some(origin);
        self.instances.save(&instance)?;
        self.fill(&instance, new, None).await?;
        self.instances.get(&instance.id)
    }
}
