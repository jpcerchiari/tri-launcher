//! Um participante sem interface de um modpack compartilhado, para testar o
//! launcher pela rede de verdade.
//!
//! `shared PASTA own MINECRAFT PROJETO...` cria e compartilha uma instância com
//! Fabric; `shared PASTA join CONVITE` entra em uma; `shared PASTA stay` volta a
//! abrir a pasta. Depois, cada linha da entrada é um comando: `add PROJETO`,
//! `drop CAMINHO`, `file CAMINHO`, `invite`, `list`, `approve`, `end`.

use launcher_core::{
    config::GameConfig,
    content::Content,
    download::Downloader,
    friends::{Card, Friends},
    instances::Instances,
    loaders::{self, Kind, Loader},
    paths::Paths,
};
use std::{path::PathBuf, time::Duration};
use tokio::io::{AsyncBufReadExt, BufReader};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = PathBuf::from(&args[0]);
    let friends = Friends::new(
        dir.join("friends.json"),
        Box::new(Card::default),
        Box::new(|_| {}),
    )?;
    friends.start_packs().await?;
    let downloader = Downloader::new()?;
    let instances = Instances::new(dir.join("instances"));
    let content = Content::new(&Paths::new(&dir), downloader.clone(), instances.clone());
    let config = GameConfig::default();
    match args[1].as_str() {
        "own" => {
            let version = loaders::versions(&downloader, Kind::Fabric, &args[2]).await?;
            let loader = Loader {
                kind: Kind::Fabric,
                version: version[0].version.clone(),
            };
            let instance = instances.create("Vila", &args[2], Some(loader), &config)?;
            for project in &args[3..] {
                content.add(&instance.id, project, &|_| {}).await?;
            }
            friends.share(&instance.id).await?;
        }
        "join" => {
            let invited = friends.open_invite(&args[2]).await?;
            let files = invited.manifest.files.iter();
            let approved: Vec<String> = files.map(|file| file.sha1.clone()).collect();
            content
                .join_shared(&friends, invited, &approved, &config, &|_| {})
                .await?;
        }
        _ => {}
    }
    let id = instances.list()?[0].id.clone();
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut open = true;
    println!("pronto {}", friends.view().packs[0].invite);
    loop {
        for (id, print) in friends.owned() {
            if content.shared_print(&id).await? != print && content.publish(&friends, &id).await? {
                println!("publicado");
            }
        }
        for due in friends.due() {
            let changed = content.apply_shared(&friends, &due, &|_| {}).await;
            println!("versão recebida: {changed:?}");
        }
        let line = tokio::select! {
            line = lines.next_line(), if open => line?,
            () = tokio::time::sleep(Duration::from_secs(2)) => {
                friends.sync_packs().await;
                continue;
            }
        };
        let Some(line) = line else {
            open = false;
            continue;
        };
        let (command, value) = line.split_once(' ').unwrap_or((&line, ""));
        match command {
            "add" => content.add(&id, value, &|_| {}).await?,
            "drop" => content.remove(&id, value).await?,
            "file" => {
                let mods = instances.game_dir(&id)?.join("mods");
                std::fs::create_dir_all(&mods)?;
                std::fs::write(mods.join(value), value)?;
            }
            "invite" => println!("{}", friends.view().packs[0].invite),
            "approve" => {
                let waiting = friends.view().packs.remove(0).waiting;
                let hashes: Vec<String> = waiting.into_iter().map(|file| file.sha1).collect();
                friends.approve(&id, &hashes)?;
            }
            "end" => friends.leave(&id)?,
            _ => {
                let mut names = Vec::new();
                for item in content.state(&id)?.items {
                    let mark = if item.from_pack { "" } else { " (próprio)" };
                    names.push(format!("{}{mark}", item.path));
                }
                names.sort();
                println!("{:#?} {names:#?}", friends.view().packs);
            }
        }
    }
}
