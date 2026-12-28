//! Mundos e servidores das instâncias, para voltar a eles com um clique.

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, Read},
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use hickory_resolver::{TokioResolver, proto::rr::RData};
use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

use crate::{
    Error, Result, files,
    friends::game_message,
    instances::{Instance, Instances},
    nbt::{self, Tag},
    paths::Paths,
};

const DEFAULT_PORT: u16 = 25565;
const MAX_ICON: u64 = 256 << 10;
const MAX_LEVEL: u64 = 64 << 20;
const PING_TIMEOUT: Duration = Duration::from_secs(5);

/// Para onde ir assim que o jogo abrir.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "target", rename_all = "lowercase")]
pub enum Join {
    /// Pasta do mundo.
    World(String),
    /// Endereço como a pessoa escreveu.
    Server(String),
    /// Código do amigo com o mundo aberto. Vira um servidor local antes de o
    /// jogo abrir.
    Friend(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Place {
    pub instance: String,
    pub join: Join,
    pub name: String,
    /// Imagem em `data:`.
    pub icon: Option<String>,
    pub last_played: Option<u64>,
    /// O jogo abre já dentro dele. Sem isso, para no menu.
    pub direct: bool,
}

/// Quantos estão jogando em um servidor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Players {
    pub online: u64,
    pub max: u64,
    pub icon: Option<String>,
}

/// Todos os mundos e servidores de uma instância, os mais recentes primeiro.
pub fn of(instances: &Instances, paths: &Paths, instance: &Instance) -> Vec<Place> {
    let mut all = find(instances, paths, instance);
    sort(&mut all);
    fill_icons(instances, &mut all);
    all
}

/// Os mais recentes entre todas as instâncias. Um servidor salvo em várias
/// aparece uma vez, com a que entrou nele por último.
pub fn recent(instances: &Instances, paths: &Paths, count: usize) -> Result<Vec<Place>> {
    // `list` já traz antes as instâncias usadas por último.
    let mut all: Vec<Place> = instances
        .list()?
        .iter()
        .flat_map(|instance| find(instances, paths, instance))
        .collect();
    sort(&mut all);
    let mut seen = HashSet::new();
    all.retain(|place| match &place.join {
        Join::World(_) | Join::Friend(_) => true,
        Join::Server(address) => seen.insert(split_address(address)),
    });
    // Metade do espaço é dos servidores, que só têm data depois da primeira
    // entrada; o que sobrar de um lado vai para o outro.
    let is_server = |place: &Place| matches!(place.join, Join::Server(_));
    let servers = all.iter().filter(|place| is_server(place)).count();
    let worlds = all.len() - servers;
    let servers_kept = servers.min(count.saturating_sub(worlds.min(count / 2)));
    let mut left = [count - servers_kept, servers_kept];
    all.retain(|place| {
        let left = &mut left[usize::from(is_server(place))];
        let keep = *left > 0;
        *left = left.saturating_sub(1);
        keep
    });
    fill_icons(instances, &mut all);
    Ok(all)
}

fn sort(all: &mut [Place]) {
    all.sort_by_key(|place| std::cmp::Reverse(place.last_played));
}

fn find(instances: &Instances, paths: &Paths, instance: &Instance) -> Vec<Place> {
    let Ok(game_dir) = instances.game_dir(&instance.id) else {
        return Vec::new();
    };
    let quick_play = has_quick_play(paths, &instance.version);
    let mut all = Vec::new();
    for entry in fs::read_dir(game_dir.join("saves")).into_iter().flatten() {
        let Some(folder) = entry.ok().and_then(|e| e.file_name().into_string().ok()) else {
            continue;
        };
        let Some((name, last_played)) = level(&game_dir.join("saves").join(&folder)) else {
            continue;
        };
        all.push(Place {
            instance: instance.id.clone(),
            name: name.unwrap_or_else(|| folder.clone()),
            join: Join::World(folder),
            icon: None,
            last_played,
            direct: quick_play,
        });
    }
    let joined = joined(instances, &instance.id);
    let servers = fs::read(game_dir.join("servers.dat")).ok();
    let servers = servers.and_then(|bytes| nbt::read(&bytes));
    let servers = servers.as_ref().and_then(|root| root.get("servers"));
    for server in servers.map(Tag::list).unwrap_or_default() {
        let field = |name: &str| server.get(name).and_then(Tag::text).map(str::to_owned);
        let hidden = server.get("hidden").and_then(Tag::number) == Some(1);
        let Some(address) = field("ip").filter(|ip| !ip.is_empty() && !hidden) else {
            continue;
        };
        all.push(Place {
            instance: instance.id.clone(),
            name: plain(&field("name").unwrap_or_else(|| address.clone())),
            icon: field("icon").map(|icon| png_url(&icon)),
            last_played: joined.get(&key(&address)).copied(),
            join: Join::Server(address),
            direct: true,
        });
    }
    all
}

/// Nome do mundo e a última vez em que foi jogado, em segundos.
fn level(dir: &Path) -> Option<(Option<String>, Option<u64>)> {
    let file = fs::File::open(dir.join("level.dat")).ok()?;
    let changed = file.metadata().and_then(|data| data.modified()).ok();
    let mut bytes = Vec::new();
    let _ = flate2::read::GzDecoder::new(file)
        .take(MAX_LEVEL)
        .read_to_end(&mut bytes);
    let root = nbt::read(&bytes);
    let data = root.as_ref().and_then(|root| root.get("Data"));
    let name = data.and_then(|data| data.get("LevelName")?.text());
    let played = data
        .and_then(|data| data.get("LastPlayed")?.number())
        .and_then(|millis| u64::try_from(millis / 1000).ok())
        .or_else(|| seconds(changed?));
    Some((name.map(plain).filter(|name| !name.is_empty()), played))
}

fn fill_icons(instances: &Instances, places: &mut [Place]) {
    for place in places {
        let Join::World(folder) = &place.join else {
            continue;
        };
        let Ok(dir) = instances.game_dir(&place.instance) else {
            continue;
        };
        let read = || {
            let path = dir.join("saves").join(folder).join("icon.png");
            let small = fs::metadata(&path).is_ok_and(|data| data.len() <= MAX_ICON);
            fs::read(path).ok().filter(|_| small)
        };
        place.icon = read().map(|bytes| png_url(&STANDARD.encode(bytes)));
    }
}

fn png_url(base64: &str) -> String {
    let clean: String = base64.split_whitespace().collect();
    format!("data:image/png;base64,{clean}")
}

/// Sem os códigos de cor do jogo.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out.trim().to_owned()
}

/// Desde a 1.20 o jogo pode abrir direto em um mundo.
fn has_quick_play(paths: &Paths, version: &str) -> bool {
    paths
        .version_dir(version)
        .ok()
        .and_then(|dir| fs::read_to_string(dir.join(format!("{version}.json"))).ok())
        .is_some_and(|json| json.contains("quickPlaySingleplayer"))
}

fn seconds(time: SystemTime) -> Option<u64> {
    Some(time.duration_since(UNIX_EPOCH).ok()?.as_secs())
}

/// O jogo não guarda quando entrou em cada servidor; o launcher anota.
fn joined(instances: &Instances, id: &str) -> HashMap<String, u64> {
    instances
        .dir(id)
        .and_then(|dir| files::read_or_default(&dir.join("servers.json")))
        .unwrap_or_default()
}

pub fn mark_joined(instances: &Instances, id: &str, address: &str) -> Result<()> {
    let mut all = joined(instances, id);
    all.insert(key(address), seconds(SystemTime::now()).unwrap_or_default());
    files::write_json(&instances.dir(id)?.join("servers.json"), &all)
}

/// O jogo começou a abrir um mundo da própria pessoa.
pub fn opening_world(line: &str) -> bool {
    game_message(line)
        .is_some_and(|text| text.starts_with("Starting integrated minecraft server version"))
}

/// Mundo jogado por último na instância.
pub fn last_world(instances: &Instances, id: &str) -> Option<Join> {
    let saves = instances.game_dir(id).ok()?.join("saves");
    fs::read_dir(&saves)
        .ok()?
        .filter_map(|entry| {
            let folder = entry.ok()?.file_name().into_string().ok()?;
            let changed = fs::metadata(saves.join(&folder).join("level.dat"))
                .and_then(|data| data.modified())
                .ok()?;
            Some((changed, folder))
        })
        .max()
        .map(|(_, folder)| Join::World(folder))
}

/// Endereço do servidor em que o jogo está entrando, se a linha do log disser.
pub fn joining(line: &str) -> Option<String> {
    let (_, rest) = line.split_once("] Connecting to ")?;
    let (host, port) = rest.rsplit_once(", ")?;
    let port: u16 = port.trim().parse().ok()?;
    let valid = !host.is_empty() && !host.contains(char::is_whitespace);
    valid.then(|| format!("{}:{port}", bracketed(host)))
}

fn bracketed(host: &str) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_owned()
    }
}

fn key(address: &str) -> String {
    let (host, port) = split_address(address);
    format!("{}:{port}", bracketed(&host))
}

/// Separa o endereço e a porta, sem maiúsculas nem o ponto final do DNS.
pub fn split_address(address: &str) -> (String, u16) {
    let address = address.trim();
    let (host, port) = match address.strip_prefix('[').and_then(|a| a.split_once(']')) {
        Some((host, rest)) => (host, rest.strip_prefix(':')),
        // Mais de um `:` sem colchetes é um IPv6 sem porta.
        None => match address.split_once(':') {
            Some((host, port)) if !port.contains(':') => (host, Some(port)),
            _ => (address, None),
        },
    };
    (
        host.trim_end_matches('.').to_lowercase(),
        port.and_then(|port| port.parse().ok())
            .unwrap_or(DEFAULT_PORT),
    )
}

/// Pergunta ao servidor quantos estão jogando, como a lista do próprio jogo.
pub async fn ping(address: &str) -> Result<Players> {
    tokio::time::timeout(PING_TIMEOUT, ask(address))
        .await
        .ok()
        .and_then(io::Result::ok)
        .ok_or(Error::ServerOffline)
}

async fn ask(address: &str) -> io::Result<Players> {
    let (host, port) = split_address(address);
    let target = if port == DEFAULT_PORT && host.parse::<std::net::IpAddr>().is_err() {
        redirect(&host).await
    } else {
        None
    };
    let target = target.unwrap_or_else(|| (host.clone(), port));
    let mut stream = TcpStream::connect(target).await?;

    // Apresentação, com o estado 1, e o pedido de status.
    let mut hello = vec![0];
    write_number(&mut hello, 767);
    write_number(&mut hello, host.len() as u32);
    hello.extend(host.as_bytes());
    hello.extend(port.to_be_bytes());
    hello.push(1);
    let mut packets = Vec::new();
    write_number(&mut packets, hello.len() as u32);
    packets.extend(hello);
    packets.extend([1, 0]);
    stream.write_all(&packets).await?;

    let _packet_size = read_number(&mut stream).await?;
    let _packet_id = read_number(&mut stream).await?;
    let size = read_number(&mut stream).await?;
    if size > 1 << 20 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut json = vec![0; size as usize];
    stream.read_exact(&mut json).await?;
    parse_status(&json).ok_or(io::ErrorKind::InvalidData.into())
}

fn parse_status(json: &[u8]) -> Option<Players> {
    #[derive(Deserialize)]
    struct Status {
        players: Count,
        #[serde(default)]
        favicon: Option<String>,
    }
    #[derive(Deserialize)]
    struct Count {
        online: i64,
        max: i64,
    }
    let status: Status = serde_json::from_slice(json).ok()?;
    let icon = status.favicon.as_deref();
    let icon = icon.and_then(|icon| icon.strip_prefix("data:image/png;base64,"));
    Some(Players {
        online: status.players.online.try_into().unwrap_or(0),
        max: status.players.max.try_into().unwrap_or(0),
        icon: icon.map(png_url),
    })
}

/// Muitos servidores escondem o endereço real em um registro SRV.
async fn redirect(host: &str) -> Option<(String, u16)> {
    let resolver = TokioResolver::builder_tokio().ok()?.build().ok()?;
    let found = resolver
        .srv_lookup(format!("_minecraft._tcp.{host}."))
        .await
        .ok()?;
    found
        .answers()
        .iter()
        .find_map(|record| match &record.data {
            RData::SRV(srv) => Some((
                srv.target.to_utf8().trim_end_matches('.').to_owned(),
                srv.port,
            )),
            _ => None,
        })
}

fn write_number(out: &mut Vec<u8>, mut value: u32) {
    while value > 0x7F {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

async fn read_number(stream: &mut TcpStream) -> io::Result<u32> {
    let mut value = 0;
    for shift in (0..35).step_by(7) {
        let byte = stream.read_u8().await?;
        value |= u32::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(io::ErrorKind::InvalidData.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::GameConfig,
        nbt::tests::{field, string},
    };
    use std::io::Write;

    #[test]
    fn splits_addresses_like_the_game() {
        for (address, host, port) in [
            ("Play.Exemplo.com", "play.exemplo.com", 25565),
            ("play.exemplo.com.:25570", "play.exemplo.com", 25570),
            ("[::1]:25570", "::1", 25570),
            ("::1", "::1", 25565),
        ] {
            assert_eq!(split_address(address), (host.to_owned(), port));
        }
        assert_eq!(
            joining("[Server Connector #1/INFO] Connecting to play.exemplo.com, 25565").as_deref(),
            Some("play.exemplo.com:25565")
        );
        assert_eq!(
            joining("[Render thread/INFO] [CHAT] Connecting to a b, 1"),
            None
        );
        assert_eq!(joining("[main/INFO] Connecting to nada"), None);
        assert_eq!(key("::1"), key("[::1]:25565"));
    }

    fn save_world(game: &Path, folder: &str, name: &str, played: i64) {
        let dir = game.join("saves").join(folder);
        fs::create_dir_all(&dir).unwrap();
        let data = [
            string("LevelName", name),
            field(4, "LastPlayed", &(played * 1000).to_be_bytes()),
            vec![0],
        ]
        .concat();
        let root = field(10, "", &[field(10, "Data", &data), vec![0]].concat());
        let file = fs::File::create(dir.join("level.dat")).unwrap();
        let mut zip = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
        zip.write_all(&root).unwrap();
        zip.finish().unwrap();
    }

    fn save_servers(game: &Path, servers: &[(&str, &str)]) {
        let mut list = vec![10];
        list.extend((servers.len() as u32).to_be_bytes());
        for (name, ip) in servers {
            list.extend([string("name", name), string("ip", ip), vec![0]].concat());
        }
        let root = field(10, "", &[field(9, "servers", &list), vec![0]].concat());
        fs::create_dir_all(game).unwrap();
        fs::write(game.join("servers.dat"), root).unwrap();
    }

    #[test]
    fn lists_recent_places_of_every_instance() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        let instances = Instances::new(dir.path().join("instances"));
        let new = |name: &str| {
            let id = instances
                .create(name, "1.21.1", None, &GameConfig::default())
                .unwrap()
                .id;
            (instances.game_dir(&id).unwrap(), id)
        };
        let ((a, _), (b, b_id)) = (new("A"), new("B"));
        save_world(&a, "velho", "§aMundo Velho", 100);
        save_world(&a, "novo", "Mundo Novo", 300);
        save_world(&b, "meio", "Mundo do Meio", 200);
        fs::create_dir_all(a.join("saves/vazia")).unwrap();
        fs::write(a.join("saves/novo/icon.png"), "png").unwrap();
        save_servers(&a, &[("Um", "um.com"), ("Dois", "dois.com")]);
        save_servers(&b, &[("Um de novo", "UM.com:25565")]);
        mark_joined(&instances, &b_id, "um.com:25565").unwrap();

        let names = |places: &[Place]| -> Vec<String> {
            places.iter().map(|place| place.name.clone()).collect()
        };
        let found = recent(&instances, &paths, 4).unwrap();
        assert_eq!(
            names(&found),
            ["Um de novo", "Mundo Novo", "Mundo do Meio", "Dois"]
        );
        assert_eq!(found[0].instance, b_id);
        assert_eq!(found[1].icon.as_deref(), Some("data:image/png;base64,cG5n"));
        assert!(!found[1].direct && found[0].direct);
        assert_eq!(recent(&instances, &paths, 10).unwrap().len(), 5);

        fs::create_dir_all(paths.version_dir("1.21.1").unwrap()).unwrap();
        fs::write(
            paths.version_dir("1.21.1").unwrap().join("1.21.1.json"),
            "--quickPlaySingleplayer",
        )
        .unwrap();
        let of_a = of(&instances, &paths, &instances.list().unwrap()[0]);
        assert_eq!(names(&of_a), ["Mundo Novo", "Mundo Velho", "Um", "Dois"]);
        assert!(of_a[0].direct);
    }

    #[tokio::test]
    async fn counts_the_players_of_a_server() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let size = read_number(&mut stream).await.unwrap();
            let mut hello = vec![0; size as usize + 2];
            stream.read_exact(&mut hello).await.unwrap();
            assert!(hello.ends_with(&[1, 1, 0]));
            let json = format!(
                r#"{{"players":{{"online":12,"max":100}},"description":"{}"}}"#,
                "a".repeat(300)
            );
            let mut body = vec![0];
            write_number(&mut body, json.len() as u32);
            body.extend(json.as_bytes());
            let mut packet = Vec::new();
            write_number(&mut packet, body.len() as u32);
            packet.extend(body);
            stream.write_all(&packet).await.unwrap();
        });
        let players = ping(&address).await.unwrap();
        assert_eq!((players.online, players.max), (12, 100));
        server.await.unwrap();
        assert!(ping(&address).await.is_err());
    }
}
