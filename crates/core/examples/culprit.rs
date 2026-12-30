//! Procura o mod que impede uma instância já instalada de abrir, com o jogo de
//! verdade no modo demo: `culprit PASTA INSTÂNCIA [projeto do Modrinth...]`.

use launcher_core::{
    content::Content,
    culprit,
    download::{Check, Downloader},
    install::{install, manifest},
    instances::Instances,
    launch::{Options, Session},
    paths::Paths,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(root), Some(id)) = (args.next(), args.next()) else {
        return Err("uso: culprit <pasta> <instância> [projeto do Modrinth...]".into());
    };
    let paths = Paths::new(std::path::absolute(root)?);
    let downloader = Downloader::new()?;
    let instances = Instances::new(paths.root.join("instances"));
    let content = Content::new(&paths, downloader.clone(), instances.clone());
    for project in args {
        content.add(&id, &project, &|_| {}).await?;
    }
    let instance = instances.get(&id)?;
    let list = manifest(&downloader, &paths).await?;
    let entry = list
        .versions
        .iter()
        .find(|version| version.id == instance.version)
        .ok_or("versão não encontrada")?;
    let installed = install(
        &downloader,
        &paths,
        entry,
        instance.loader.as_ref(),
        Check::Size,
        &|_, _| {},
    )
    .await?;
    let session = Session {
        username: "Demo".into(),
        uuid: "0".repeat(32),
        access_token: "demo".into(),
        xuid: String::new(),
    };
    let options = Options {
        game_dir: instances.game_dir(&id)?,
        memory_mb: instance.memory_mb,
        demo: true,
        ..Options::default()
    };
    let test_mods = instances.dir(&id)?.join("search/mods");
    let started = std::time::Instant::now();
    let watch = tokio::spawn(async move {
        let mut last = Vec::new();
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            let mut now: Vec<String> = std::fs::read_dir(&test_mods)
                .into_iter()
                .flatten()
                .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                .collect();
            now.sort();
            if now != last {
                println!("{:.0?} {now:?}", started.elapsed());
                last = now;
            }
        }
    });
    let report = culprit::investigate(
        &content,
        &instance,
        &installed,
        &paths,
        &session,
        &options,
        &|progress| println!("teste {} de {}", progress.done_files, progress.total_files),
    )
    .await?;
    watch.abort();
    println!("{:.0?} {}", started.elapsed(), report.message);
    for problem in report.problems {
        println!("{} {:?}", problem.text, problem.fixes);
    }
    Ok(())
}
