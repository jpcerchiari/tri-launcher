//! O que cada versão de um modpack compartilhado mudou na instância.

use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use super::{Content, Item, State};
use crate::{Result, files, modrinth::ProjectType};

/// Quantas mudanças ficam guardadas.
const KEEP: usize = 30;

/// Uma versão instalada.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Changes {
    /// Quando foi instalada, em segundos.
    pub when: u64,
    /// Resumo em uma linha.
    pub summary: String,
    /// Versão do jogo e do loader, se mudou.
    pub game: Option<String>,
    /// Versão do modpack do Modrinth, se mudou.
    pub pack: Option<String>,
    pub added: Vec<String>,
    pub updated: Vec<String>,
    pub removed: Vec<String>,
    /// Itens da própria pessoa que não existem para a versão nova do jogo.
    pub disabled: Vec<String>,
}

impl Changes {
    pub(super) fn between(old: &State, new: &State, game: Option<String>) -> Self {
        let mut changes = Self {
            when: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |time| time.as_secs()),
            game,
            ..Self::default()
        };
        if let Some(pack) = &new.pack
            && old.pack.as_ref().map(|old| &old.version) != Some(&pack.version)
        {
            changes.pack = Some(named(&pack.title, &pack.version_number));
        }
        let mut only_mods = true;
        for item in new.items.iter().filter(|item| item.from_pack) {
            let list = match old.items.iter().find(|one| same(one, item)) {
                None => &mut changes.added,
                Some(one) if one.sha1 != item.sha1 => &mut changes.updated,
                Some(_) => continue,
            };
            list.push(named(&item.title, &item.version_number));
            only_mods &= item.kind == ProjectType::Mod;
        }
        for item in old.items.iter().filter(|item| item.from_pack) {
            if !new.items.iter().any(|one| same(one, item)) {
                changes.removed.push(item.title.clone());
                only_mods &= item.kind == ProjectType::Mod;
            }
        }
        for item in new
            .items
            .iter()
            .filter(|one| !one.from_pack && one.disabled)
        {
            let before = old.items.iter().find(|one| same(one, item));
            if before.is_some_and(|one| !one.disabled) {
                changes.disabled.push(item.title.clone());
            }
        }
        for list in [
            &mut changes.added,
            &mut changes.updated,
            &mut changes.removed,
            &mut changes.disabled,
        ] {
            list.sort_by_key(|title| title.to_lowercase());
        }
        changes.summary = changes.summarize(if only_mods { "mod" } else { "item" });
        changes
    }

    fn summarize(&self, noun: &str) -> String {
        let mut parts: Vec<String> = self.game.iter().chain(&self.pack).cloned().collect();
        let mut noun = Some(noun);
        for (list, verb) in [
            (&self.added, "adicionado"),
            (&self.updated, "atualizado"),
            (&self.removed, "removido"),
        ] {
            let plural = match list.len() {
                0 => continue,
                1 => "",
                _ => "s",
            };
            // O substantivo só aparece na primeira contagem.
            let noun = noun.take().map(|noun| format!("{noun}{plural} "));
            let noun = noun.unwrap_or_default();
            parts.push(format!("{} {noun}{verb}{plural}", list.len()));
        }
        if parts.is_empty() {
            return "Ajustes no conteúdo".into();
        }
        parts.join(", ")
    }
}

fn named(title: &str, version: &str) -> String {
    format!("{title} {version}").trim().to_owned()
}

/// O mesmo projeto, em qualquer versão. Sem projeto, vale o arquivo.
fn same(a: &Item, b: &Item) -> bool {
    match (&a.project, &b.project) {
        (Some(a), Some(b)) => a == b,
        _ => a.path == b.path || a.sha1 == b.sha1,
    }
}

impl Content {
    fn changes_path(&self, id: &str) -> Result<PathBuf> {
        Ok(self.instances.dir(id)?.join("changes.json"))
    }

    /// Mudanças recebidas de um modpack compartilhado, da mais nova para a mais
    /// antiga.
    pub fn changes(&self, id: &str) -> Result<Vec<Changes>> {
        files::read_or_default(&self.changes_path(id)?)
    }

    pub(super) fn record_changes(&self, id: &str, changes: &Changes) -> Result<()> {
        let mut all = self.changes(id)?;
        all.insert(0, changes.clone());
        all.truncate(KEEP);
        files::write_json(&self.changes_path(id)?, &all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(project: &str, version: &str, from_pack: bool) -> Item {
        Item {
            kind: ProjectType::Mod,
            title: project.to_uppercase(),
            path: format!("mods/{project}-{version}.jar"),
            sha1: format!("{project}{version}"),
            project: Some(project.into()),
            version: None,
            version_number: version.into(),
            dependency: false,
            from_pack,
            disabled: false,
        }
    }

    fn state(items: Vec<Item>) -> State {
        State { pack: None, items }
    }

    #[test]
    fn tells_what_changed() {
        let old = state(vec![
            item("a", "1", true),
            item("b", "1", true),
            item("c", "1", true),
            item("meu", "1", false),
        ]);
        let mut mine = item("meu", "1", false);
        mine.disabled = true;
        let new = state(vec![
            item("a", "1", true),
            item("b", "2", true),
            item("d", "1", true),
            item("e", "1", true),
            mine,
        ]);
        let changes = Changes::between(&old, &new, None);
        assert_eq!(changes.added, ["D 1", "E 1"]);
        assert_eq!(changes.updated, ["B 2"]);
        assert_eq!(changes.removed, ["C"]);
        assert_eq!(changes.disabled, ["MEU"]);
        assert_eq!(
            changes.summary,
            "2 mods adicionados, 1 atualizado, 1 removido"
        );
    }

    #[test]
    fn a_new_game_version_comes_first() {
        let mut shader = item("s", "1", true);
        shader.kind = ProjectType::Shader;
        let game = Some("Minecraft 1.21.4".to_owned());
        let changes = Changes::between(&state(vec![]), &state(vec![shader]), game);
        assert_eq!(changes.summary, "Minecraft 1.21.4, 1 item adicionado");
        let same = Changes::between(&state(vec![]), &state(vec![]), None);
        assert_eq!(same.summary, "Ajustes no conteúdo");
    }
}
