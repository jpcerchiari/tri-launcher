//! Instala um modpack em uma versão antiga, atualiza e desfaz, conferindo o
//! disco: `cargo run --example pack -- <projeto> <versão antiga> <pasta>`

use std::path::Path;

use launcher_core::{
    config::GameConfig, content::Content, download::Downloader, instances::Instances, paths::Paths,
};

fn check(content: &Content, id: &str, game: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let state = content.state(id)?;
    for item in &state.items {
        if !game.join(&item.path).exists() {
            return Err(format!("falta {}", item.path).into());
        }
    }
    let jars = std::fs::read_dir(game.join("mods"))?.count();
    let mods = state.items.iter().filter(|i| i.path.starts_with("mods/"));
    let pack = state.pack.map(|p| p.version_number).unwrap_or_default();
    Ok(format!(
        "{pack}: {} mods, {jars} arquivos em mods/",
        mods.count()
    ))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [project, version, root] = args.as_slice() else {
        return Err("uso: pack <projeto> <versão antiga> <pasta>".into());
    };
    let paths = Paths::new(root);
    let instances = Instances::new(paths.root.join("instances"));
    let content = Content::new(&paths, Downloader::new()?, instances.clone());
    let config = GameConfig::default();
    let created = content
        .create_from_pack(project, Some(version), project, &config, &|_| {})
        .await?;
    let id = created.id;
    let game = instances.game_dir(&id)?;
    println!(
        "instalado   {} {:?}",
        check(&content, &id, &game)?,
        created.loader
    );
    let picks: Vec<String> = content
        .updates(&id)
        .await?
        .into_iter()
        .map(|update| update.version)
        .collect();
    let changed = content.update(&id, &picks, &|_| {}).await?;
    let now = instances.get(&id)?;
    println!(
        "atualizado  {} ({changed} mudanças) {} {:?}",
        check(&content, &id, &game)?,
        now.version,
        now.loader
    );
    content.undo(&id)?;
    let now = instances.get(&id)?;
    println!(
        "desfeito    {} {} {:?}",
        check(&content, &id, &game)?,
        now.version,
        now.loader
    );
    Ok(())
}
