//! Um amigo sem interface, para testar o launcher pela rede de verdade.
//!
//! `friend PASTA [CÓDIGO]` aceita todo pedido e tenta entrar nos mundos
//! abertos. `HIDE` oculta o IP. Com `INSTANCE` e `PORT`, mostra um mundo da instância na porta.

use std::{path::PathBuf, time::Duration};

use launcher_core::{
    content::Content,
    download::Downloader,
    friends::{Bond, Card, Friends},
    instances::Instances,
    paths::Paths,
    places,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().ok_or("informe uma pasta")?);
    let friends = Friends::new(
        dir.join("friends.json"),
        Box::new(|| Card {
            name: "Amigo de teste".into(),
            uuid: None,
        }),
        Box::new(|event| println!("{event:?}")),
    )?;
    friends.hide_ip(std::env::var_os("HIDE").is_some()).await?;
    friends.enable().await?;
    println!("código {}", friends.view().code.unwrap_or_default());
    if let Some(code) = args.next() {
        friends.add(&code).await?;
    }
    if let (Ok(id), Ok(port)) = (std::env::var("INSTANCE"), std::env::var("PORT")) {
        let instances = Instances::new(dir.join("instances"));
        let content = Content::new(&Paths::new(&dir), Downloader::new()?, instances);
        friends
            .host(content.hosted(&id, port.parse()?).await?)
            .await;
    }
    let mut entered = false;
    loop {
        for friend in friends.view().friends {
            if friend.bond == Bond::Received {
                friends.accept(&friend.id).await?;
            }
            if let (Some(world), false) = (friend.world, entered) {
                println!("{world:?}");
                println!("mods: {}", friends.files(&friend.id).await?.len());
                let tunnel = friends.join(&friend.id).await?;
                let players = places::ping(&format!("127.0.0.1:{}", tunnel.port)).await;
                println!("no mundo: {players:?}");
                entered = true;
            }
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
        friends.refresh().await;
    }
}
