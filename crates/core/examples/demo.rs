//! Instala uma versão e abre o jogo no modo demo oficial, sem conta.
//! Serve para testar a instalação e a config universal, com agachar no Ctrl: `cargo run --example demo -- 1.8.9 /tmp/dados`

use launcher_core::{
    config::GameConfig,
    download::{Check, Downloader},
    install::{install, manifest},
    instances::Instances,
    launch::{Options, Session, launch},
    logs::LogParser,
    paths::Paths,
};
use tokio::io::{AsyncBufReadExt, BufReader};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(id), Some(root)) = (args.next(), args.next()) else {
        return Err("uso: demo <versão> <pasta>".into());
    };
    let paths = Paths::new(root);
    let downloader = Downloader::new()?;
    let list = manifest(&downloader, &paths).await?;
    let entry = list
        .versions
        .iter()
        .find(|v| v.id == id)
        .ok_or("versão não encontrada")?;
    let started = std::time::Instant::now();
    let installed = install(&downloader, &paths, entry, Check::Size, &|_, _| {}).await?;
    eprintln!("instalado em {:.1?}", started.elapsed());

    let config = GameConfig {
        keys: [("key.sneak".into(), "key.keyboard.left.control".into())].into(),
        language: Some("pt_br".into()),
        memory_mb: Some(2048),
        ..GameConfig::default()
    };
    let instances = Instances::new(paths.root.join("instances"));
    let mut instance = instances.create(&id, &id, &config)?;
    instances.first_run(&mut instance, &installed, &config)?;

    let session = Session {
        username: "Demo".into(),
        uuid: "00000000000000000000000000000000".into(),
        access_token: "token-de-teste".into(),
        xuid: String::new(),
    };
    let options = Options {
        game_dir: instances.game_dir(&instance.id)?,
        memory_mb: instance.memory_mb,
        demo: true,
        ..Options::default()
    };
    let mut child = launch(&installed, &paths, &session, &options).await?;
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    tokio::spawn(async move {
        let mut errors = BufReader::new(child.stderr.take().unwrap()).lines();
        while let Ok(Some(line)) = errors.next_line().await {
            eprintln!("{line}");
        }
        let _ = child.wait().await;
    });
    let mut parser = LogParser::new(&session);
    while let Some(line) = lines.next_line().await? {
        for line in parser.push(&line) {
            println!("{line}");
        }
    }
    Ok(())
}
