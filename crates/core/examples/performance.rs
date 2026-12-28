//! Aplica um perfil de desempenho e lista as atualizações de uma instância.
//! Uso: `cargo run --example performance -- <pasta> <minecraft> [fabric|quilt|neoforge|forge]`

use launcher_core::{
    config::GameConfig,
    content::{Content, Level},
    download::Downloader,
    instances::Instances,
    loaders::{self, Kind, Loader},
    paths::Paths,
};

#[tokio::main]
async fn main() -> launcher_core::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let paths = Paths::new(&args[0]);
    let downloader = Downloader::new()?;
    let instances = Instances::new(paths.root.join("instances"));
    let kind = match args.get(2).map(String::as_str) {
        Some("fabric") => Some(Kind::Fabric),
        Some("quilt") => Some(Kind::Quilt),
        Some("neoforge") => Some(Kind::NeoForge),
        Some("forge") => Some(Kind::Forge),
        _ => None,
    };
    let loader = match kind {
        Some(kind) => loaders::versions(&downloader, kind, &args[1])
            .await?
            .into_iter()
            .next()
            .map(|found| Loader {
                kind,
                version: found.version,
            }),
        None => None,
    };
    let config = GameConfig::default();
    let id = instances.create("Teste", &args[1], loader, &config)?.id;
    let content = Content::new(&paths, downloader, instances.clone());
    for planned in content.performance_plan(&id).await?.mods {
        println!("{:?} {}", planned.state, planned.title);
    }
    content
        .set_performance(&id, Level::Fast, &config, &|_| {})
        .await?;
    println!("loader: {:?}", instances.get(&id)?.loader);
    for item in content.state(&id)?.items {
        println!("{} {} {}", item.path, item.version_number, item.dependency);
    }
    for planned in content.performance_plan(&id).await?.mods {
        println!("depois: {:?} {}", planned.state, planned.title);
    }
    println!("atualizações: {}", content.updates(&id).await?.len());
    Ok(())
}
