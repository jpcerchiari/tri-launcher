//! Mostra o jogo aberto no perfil do Discord, pelo socket do aplicativo.

use std::{io, path::PathBuf, time::Duration};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
    time::sleep,
};

const RETRY: Duration = Duration::from_secs(20);
const MAX_FRAME: u32 = 1 << 20;
/// Pastas do aplicativo nativo, do Flatpak e do Snap.
const FOLDERS: [&str; 6] = [
    "",
    "app/com.discordapp.Discord",
    "app/dev.vencord.Vesktop",
    ".flatpak/com.discordapp.Discord/xdg-run",
    ".flatpak/dev.vencord.Vesktop/xdg-run",
    "snap.discord",
];

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

pub struct Activity {
    pub title: String,
    pub detail: String,
    /// Início, em segundos desde 1970.
    pub started: u64,
}

/// Mantém a atividade enquanto o futuro existir; ao ser descartado, a conexão
/// fecha e o Discord a remove. O Discord pode ser aberto depois do jogo.
pub async fn show(app: &str, activity: &Activity) {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let sockets: Vec<_> = FOLDERS
        .iter()
        .filter_map(|folder| Some(runtime.as_ref()?.join(folder)))
        .flat_map(|folder| (0..10).map(move |n| folder.join(format!("discord-ipc-{n}"))))
        .collect();
    loop {
        for socket in &sockets {
            if let Ok(stream) = UnixStream::connect(socket).await {
                let _ = present(stream, app, activity).await;
            }
        }
        sleep(RETRY).await;
    }
}

/// Só termina quando a conexão cai.
async fn present(mut stream: UnixStream, app: &str, activity: &Activity) -> io::Result<()> {
    send(&mut stream, HANDSHAKE, &json!({ "v": 1, "client_id": app })).await?;
    loop {
        let (kind, message) = receive(&mut stream).await?;
        match kind {
            PING => send(&mut stream, PONG, &message).await?,
            CLOSE => return Ok(()),
            FRAME if message["evt"] == "READY" => {
                send(&mut stream, FRAME, &command(activity)).await?;
            }
            _ => {}
        }
    }
}

fn command(activity: &Activity) -> Value {
    // O Discord recusa textos com menos de 2 ou mais de 128 caracteres.
    let line = |text: &str| {
        let text: String = text.trim().chars().take(128).collect();
        (text.chars().count() >= 2).then_some(text)
    };
    let mut content = json!({ "timestamps": { "start": activity.started } });
    for (key, text) in [("details", &activity.title), ("state", &activity.detail)] {
        if let Some(text) = line(text) {
            content[key] = text.into();
        }
    }
    json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": std::process::id(), "activity": content },
        "nonce": "tri-launcher",
    })
}

async fn send(stream: &mut UnixStream, kind: u32, message: &Value) -> io::Result<()> {
    let body = message.to_string();
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend(kind.to_le_bytes());
    frame.extend((body.len() as u32).to_le_bytes());
    frame.extend(body.as_bytes());
    stream.write_all(&frame).await
}

async fn receive(stream: &mut UnixStream) -> io::Result<(u32, Value)> {
    let kind = stream.read_u32_le().await?;
    let length = stream.read_u32_le().await?;
    if length > MAX_FRAME {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; length as usize];
    stream.read_exact(&mut body).await?;
    Ok((kind, serde_json::from_slice(&body).unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn shows_the_game_and_leaves_with_it() {
        let (ours, mut discord) = UnixStream::pair().unwrap();
        let game = tokio::spawn(async move {
            let activity = Activity {
                title: "Fabulously Optimized".into(),
                detail: "x".into(),
                started: 5,
            };
            present(ours, "123", &activity).await
        });
        let (kind, hello) = receive(&mut discord).await.unwrap();
        assert_eq!((kind, &hello["client_id"]), (HANDSHAKE, &json!("123")));
        send(&mut discord, FRAME, &json!({ "evt": "READY" }))
            .await
            .unwrap();
        let (_, sent) = receive(&mut discord).await.unwrap();
        assert_eq!(sent["cmd"], "SET_ACTIVITY");
        assert_eq!(
            sent["args"]["activity"],
            json!({ "details": "Fabulously Optimized", "timestamps": { "start": 5 } })
        );
        send(&mut discord, PING, &json!({ "a": 1 })).await.unwrap();
        let pong = receive(&mut discord).await.unwrap();
        assert_eq!(pong, (PONG, json!({ "a": 1 })));
        game.abort();
        assert!(receive(&mut discord).await.is_err());
    }
}
