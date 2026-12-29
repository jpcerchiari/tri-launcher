//! Perfis de desempenho: mods de otimização e opções de vídeo.

use futures_util::{StreamExt, TryStreamExt, stream};
use serde::{Deserialize, Serialize};

use super::{Change, Content, Report, State, item, target};
use crate::{
    Error, Result,
    config::{GameConfig, Line},
    crash,
    instances::Instance,
    loaders::{self, Kind, Loader},
    modrinth::{ProjectType, Target},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Quality,
    Balanced,
    Fast,
}

/// Mod de otimização: endereço no Modrinth e identificadores dos mods que
/// fazem o mesmo trabalho, com os quais ele não pode conviver.
struct Booster {
    slug: &'static str,
    title: &'static str,
    same: &'static [&'static str],
}

const RENDERERS: &[&str] = &[
    "sodium",
    "embeddium",
    "rubidium",
    "magnesium",
    "xenon",
    "vulkanmod",
    "optifine",
];

const BOOSTERS: [Booster; 8] = [
    Booster {
        slug: "sodium",
        title: "Sodium",
        same: RENDERERS,
    },
    // Só entra onde não existe Sodium.
    Booster {
        slug: "embeddium",
        title: "Embeddium",
        same: RENDERERS,
    },
    Booster {
        slug: "lithium",
        title: "Lithium",
        same: &["lithium", "canary", "radium"],
    },
    Booster {
        slug: "ferrite-core",
        title: "FerriteCore",
        same: &["ferritecore"],
    },
    Booster {
        slug: "entityculling",
        title: "Entity Culling",
        same: &["entityculling"],
    },
    Booster {
        slug: "immediatelyfast",
        title: "ImmediatelyFast",
        same: &["immediatelyfast", "optifine"],
    },
    Booster {
        slug: "modernfix",
        title: "ModernFix",
        same: &["modernfix"],
    },
    Booster {
        slug: "dynamic-fps",
        title: "Dynamic FPS",
        same: &["dynamic_fps"],
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Availability {
    Installed,
    Install,
    Unavailable,
}

#[derive(Debug, Clone, Serialize)]
pub struct Planned {
    pub slug: &'static str,
    pub title: &'static str,
    pub state: Availability,
}

/// O que o perfil fará na instância.
#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    /// Loader que será adicionado; os mods dependem dele.
    pub loader: Option<Loader>,
    pub mods: Vec<Planned>,
}

/// Nome dos renderizadores que podem ocupar o lugar do Sodium.
fn title_of(id: &str) -> Option<&'static str> {
    Some(match id {
        "embeddium" => "Embeddium",
        "rubidium" => "Rubidium",
        "magnesium" => "Magnesium",
        "xenon" => "Xenon",
        "vulkanmod" => "VulkanMod",
        "optifine" => "OptiFine",
        _ => return None,
    })
}

impl Content {
    pub async fn performance_plan(&self, id: &str) -> Result<Plan> {
        let instance = self.instances.get(id)?;
        let mut target = target(&instance);
        let mut loader = None;
        if target.loader.is_none() {
            let found =
                loaders::versions(&self.downloader, Kind::Fabric, &instance.version).await?;
            loader = found
                .iter()
                .find(|version| version.stable)
                .or(found.first())
                .map(|version| Loader {
                    kind: Kind::Fabric,
                    version: version.version.clone(),
                });
            target.loader.clone_from(&loader);
        }
        let present = crash::mod_ids(&self.instances.game_dir(id)?);
        let checks = BOOSTERS.iter().map(|booster| {
            let (target, present) = (&target, &present);
            async move {
                let rival = booster.same.iter().find(|id| present.contains(**id));
                let (title, state) = match rival {
                    Some(id) => (
                        title_of(id).unwrap_or(booster.title),
                        Availability::Installed,
                    ),
                    None if target.loader.is_some()
                        && self.exists(booster.slug, target).await? =>
                    {
                        (booster.title, Availability::Install)
                    }
                    None => (booster.title, Availability::Unavailable),
                };
                Ok::<_, Error>(Planned {
                    slug: booster.slug,
                    title,
                    state,
                })
            }
        });
        let checks: Vec<_> = checks.collect();
        let mut mods: Vec<Planned> = stream::iter(checks).buffered(8).try_collect().await?;
        // Sem nenhum mod disponível, o loader não teria uso.
        if !mods.iter().any(|m| m.state == Availability::Install) {
            loader = None;
        }
        // Um renderizador basta, e o Sodium vem antes.
        let sodium = mods[0].state != Availability::Unavailable;
        let embeddium = mods[1].state != Availability::Unavailable;
        mods.remove(usize::from(sodium || !embeddium));
        Ok(Plan { loader, mods })
    }

    async fn exists(&self, slug: &str, target: &Target) -> Result<bool> {
        match self
            .api
            .best_version(slug, ProjectType::Mod, Some(target))
            .await
        {
            Ok(_) => Ok(true),
            Err(Error::NoCompatibleVersion(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Instala os mods que faltam e ajusta o vídeo. Conta como uma mudança
    /// só, que pode ser desfeita.
    pub async fn set_performance(
        &self,
        id: &str,
        level: Level,
        config: &GameConfig,
        report: Report<'_>,
    ) -> Result<()> {
        let plan = self.performance_plan(id).await?;
        let mut instance = self.instances.get(id)?;
        let old = self.state(id)?;
        let mut new: State = old.clone();
        if plan.loader.is_some() {
            instance.loader = plan.loader;
        }
        let wanted: Vec<&str> = plan
            .mods
            .iter()
            .filter(|planned| planned.state == Availability::Install)
            .map(|planned| planned.slug)
            .collect();
        let mut installed = self.projects(&old).await?.into_values().collect();
        let mut jobs = Vec::new();
        for slug in wanted {
            for choice in self
                .api
                .resolve(slug, &target(&instance), &installed)
                .await?
            {
                installed.insert(choice.version.project_id.clone());
                jobs.push(self.job(&choice.version)?);
                let mut added = item(choice.kind, choice.title, &choice.version)?;
                added.dependency = choice.dependency;
                super::put(&mut new.items, added);
            }
        }
        self.downloader
            .all(&jobs, crate::download::Check::Size, report)
            .await?;
        instance.performance = Some(level);
        let options = self.video(&instance, level, config)?;
        let change = Change {
            trial: true,
            options,
            ..Change::default()
        };
        self.commit(instance, old, new, change).await
    }

    /// Opções de vídeo do perfil. Vazio antes da primeira abertura: elas
    /// entram depois da config universal.
    fn video(&self, instance: &Instance, level: Level, config: &GameConfig) -> Result<Vec<Line>> {
        let path = self.instances.game_dir(&instance.id)?.join("options.txt");
        if instance.new || !path.exists() {
            return Ok(Vec::new());
        }
        let current =
            std::fs::read_to_string(&path).map_err(|source| Error::Io { path, source })?;
        Ok(options(level, &current, config)
            .into_iter()
            .map(|(key, value)| (key, Some(value)))
            .collect())
    }
}

/// Linhas do `options.txt` de cada perfil, no formato que o arquivo já usa.
pub fn options(level: Level, current: &str, config: &GameConfig) -> Vec<(String, String)> {
    let pick = |quality: &str, balanced: &str, fast: &str| {
        match level {
            Level::Quality => quality,
            Level::Balanced => balanced,
            Level::Fast => fast,
        }
        .to_owned()
    };
    let present = |key: &str| {
        current
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(k, _)| *k == key)
            .map(|(_, value)| value)
    };
    let fast = level == Level::Fast;
    let mut out = vec![
        ("renderDistance", pick("16", "12", "8")),
        ("simulationDistance", pick("12", "8", "5")),
        ("particles", pick("0", "1", "2")),
        ("mipmapLevels", pick("4", "4", "2")),
        ("biomeBlendRadius", pick("3", "2", "0")),
        ("entityDistanceScaling", pick("1.25", "1.0", "0.75")),
        ("entityShadows", pick("true", "true", "false")),
        // 260 é "ilimitado".
        (
            "maxFps",
            if fast {
                260
            } else {
                config.max_fps.unwrap_or(120)
            }
            .to_string(),
        ),
        (
            "enableVsync",
            (!fast && config.vsync.unwrap_or(true)).to_string(),
        ),
    ];
    // Estas mudaram de nome ou de formato entre as versões.
    if let Some(value) = present("renderClouds") {
        let quote = if value.starts_with('"') { "\"" } else { "" };
        let clouds = pick("true", "fast", "false");
        out.push(("renderClouds", format!("{quote}{clouds}{quote}")));
    }
    if let Some(value) = present("ao") {
        let numeric = value.parse::<u8>().is_ok();
        out.push((
            "ao",
            if numeric {
                pick("2", "2", "0")
            } else {
                pick("true", "true", "false")
            },
        ));
    }
    if present("graphicsMode").is_some() {
        out.push(("graphicsMode", pick("1", "1", "0")));
    }
    if present("fancyGraphics").is_some() {
        out.push(("fancyGraphics", pick("true", "true", "false")));
    }
    if present("cutoutLeaves").is_some() {
        out.push(("cutoutLeaves", pick("true", "true", "false")));
    }
    // Outro valor faria o jogo trocar as opções acima pelas do conjunto dele.
    if present("graphicsPreset").is_some() {
        out.push(("graphicsPreset", "\"custom\"".to_owned()));
    }
    out.into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_follow_the_format_of_the_file() {
        let value = |current: &str, key: &str| {
            options(Level::Fast, current, &GameConfig::default())
                .into_iter()
                .find(|(k, _)| k == key)
                .map(|(_, value)| value)
        };
        let new = "ao:true\nrenderClouds:\"true\"\ngraphicsPreset:\"fancy\"\n";
        assert_eq!(value(new, "ao").as_deref(), Some("false"));
        assert_eq!(value(new, "renderClouds").as_deref(), Some("\"false\""));
        assert_eq!(value(new, "graphicsPreset").as_deref(), Some("\"custom\""));
        assert_eq!(value(new, "fancyGraphics"), None);
        let old = "ao:2\nrenderClouds:true\nfancyGraphics:true\n";
        assert_eq!(value(old, "ao").as_deref(), Some("0"));
        assert_eq!(value(old, "renderClouds").as_deref(), Some("false"));
        assert_eq!(value(old, "fancyGraphics").as_deref(), Some("false"));
        assert_eq!(value(old, "graphicsPreset"), None);
    }

    #[test]
    fn frame_limit_returns_to_the_universal_config() {
        let config = GameConfig {
            max_fps: Some(144),
            vsync: Some(false),
            ..GameConfig::default()
        };
        let lines = options(Level::Balanced, "", &config);
        assert!(lines.contains(&("maxFps".into(), "144".into())));
        assert!(lines.contains(&("enableVsync".into(), "false".into())));
    }
}
