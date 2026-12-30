//! Cria uma instância, passa-a por código e compara os arquivos.
//!
//! `cargo run --example code -- PASTA pack PROJETO [EXTRA...]`
//! `cargo run --example code -- PASTA MINECRAFT PROJETO...` (com Fabric)

use std::{collections::BTreeMap, path::Path, time::Instant};

use launcher_core::{
    config::GameConfig,
    content::Content,
    download::Downloader,
    instances::Instances,
    loaders::{self, Kind, Loader},
    paths::Paths,
};

fn files(dir: &Path, base: &Path, out: &mut BTreeMap<String, u64>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, base, out);
        } else {
            let name = path.strip_prefix(base).unwrap().display().to_string();
            out.insert(name, entry.metadata().unwrap().len());
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let paths = Paths::new(args[0].clone());
    let downloader = Downloader::new()?;
    let instances = Instances::new(paths.root.join("instances"));
    let content = Content::new(&paths, downloader.clone(), instances.clone());
    let config = GameConfig::default();
    let (first, extras) = if args[1] == "pack" {
        let first = content
            .create_from_pack(&args[2], None, "Do código", &config, &|_| {})
            .await?;
        (first, &args[3..])
    } else {
        let version = loaders::versions(&downloader, Kind::Fabric, &args[1]).await?;
        let loader = Loader {
            kind: Kind::Fabric,
            version: version[0].version.clone(),
        };
        let first = instances.create("Do código", &args[1], Some(loader), &config)?;
        (first, &args[2..])
    };
    for project in extras {
        content.add(&first.id, project, &|_| {}).await?;
    }
    let started = Instant::now();
    let code = content.share_code(&first.id).await?;
    println!("{} caracteres em {:?}", code.code.len(), started.elapsed());
    println!("{} itens, fora: {:?}", code.items, code.left_out);
    println!("{}", code.code);
    let preview = content.read_code(&code.code).await?;
    println!("{preview:#?}");
    let second = content.import_code(&code.code, &config, &|_| {}).await?;
    let list = |id: &str| {
        let dir = instances.game_dir(id).unwrap();
        let mut found = BTreeMap::new();
        files(&dir, &dir, &mut found);
        found
    };
    let (before, after) = (list(&first.id), list(&second.id));
    assert_eq!(before, after);
    assert_eq!(
        (first.version, first.loader),
        (second.version, second.loader)
    );
    println!("{} arquivos iguais em “{}”", after.len(), second.name);
    Ok(())
}
