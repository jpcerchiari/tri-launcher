//! Leva instâncias de verdade para outro Minecraft e mostra o resultado.
//!
//! `cargo run --example migrate -- PASTA pack|MINECRAFT PROJETO... para MINECRAFT`

use launcher_core::{
    config::GameConfig,
    content::Content,
    download::Downloader,
    instances::Instances,
    loaders::{self, Kind, Loader},
    paths::Paths,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let paths = Paths::new(args[0].clone());
    let to = args.iter().position(|one| one == "para").unwrap();
    let downloader = Downloader::new()?;
    let instances = Instances::new(paths.root.join("instances"));
    let content = Content::new(&paths, downloader.clone(), instances.clone());
    let config = GameConfig::default();
    let first = if args[1] == "pack" {
        let version = content.api().version(&args[2]).await?;
        content
            .create_from_pack(
                &version.project_id,
                Some(&args[2]),
                "Pack",
                &config,
                &|_| {},
            )
            .await?
    } else {
        let found = loaders::versions(&downloader, Kind::Fabric, &args[1]).await?;
        let loader = Loader {
            kind: Kind::Fabric,
            version: found[0].version.clone(),
        };
        let first = instances.create("Teste", &args[1], Some(loader), &config)?;
        for project in &args[2..to] {
            content.add(&first.id, project, &|_| {}).await?;
        }
        // Um mod solto do Modrinth e outro que ninguém conhece.
        let mods = instances.game_dir(&first.id)?.join("mods");
        let mut state = content.state(&first.id)?;
        state.items.remove(0);
        std::fs::write(
            instances.dir(&first.id)?.join("content.json"),
            serde_json::to_vec(&state)?,
        )?;
        std::fs::write(mods.join("caseiro.jar"), "caseiro")?;
        first
    };
    let before = std::fs::read(instances.dir(&first.id)?.join("content.json"))?;
    let plan = content.migration(&first.id, &args[to + 1]).await?;
    println!("{plan:#?}");
    let copy = content.migrate(&first.id, &args[to + 1], &|_| {}).await?;
    println!("{} {} {:?}", copy.name, copy.version, copy.loader);
    for item in content.state(&copy.id)?.items {
        println!("{} {}", if item.disabled { "-" } else { "+" }, item.path);
    }
    for id in [&first.id, &copy.id] {
        let mut names: Vec<_> = std::fs::read_dir(instances.game_dir(id)?.join("mods"))?
            .map(|one| one.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        println!("{id}: {names:?}");
    }
    let after = std::fs::read(instances.dir(&first.id)?.join("content.json"))?;
    assert_eq!(before, after);
    Ok(())
}
