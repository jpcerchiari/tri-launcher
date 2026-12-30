//! Amigos: quem está online, quais mundos abriram e o túnel para entrar neles.
//!
//! Cada launcher tem uma chave própria, e a parte pública dela é o código de
//! amigo. A conexão é direta entre os computadores, pelo iroh; quando isso não
//! é possível, passa cifrada por um retransmissor. Um desconhecido só consegue
//! deixar um pedido de amizade.

use std::{
    collections::HashMap,
    fs,
    io::Write,
    net::Ipv4Addr,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use futures_util::future::join_all;
use iroh::{
    Endpoint, EndpointId, SecretKey,
    address_lookup::AddrFilter,
    endpoint::{Builder, Connection, Incoming, RecvStream, SendStream, presets},
    tls::CaTlsConfig,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha1::{Digest, Sha1};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    task::{JoinHandle, JoinSet},
    time::timeout,
};

use crate::{Error, Result, error::IoContext, files, loaders::Loader};

mod packs;

pub(crate) use packs::digest;
pub use packs::{Due, Invited, Manifest, PackView, is_invite};
use packs::{Packs, Signed};

const ALPN: &[u8] = b"tri-launcher/friends/1";
const PREFIX: &str = "tri-";
const REPLY: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 12 });
/// Sem notícias por este tempo, o amigo aparece como offline.
const FRESH: Duration = Duration::from_secs(80);
const MAX_MESSAGE: usize = 1 << 20;
const MAX_FRIENDS: usize = 100;
const MAX_REQUESTS: usize = 20;
const MAX_REFUSED: usize = 200;
const MAX_CONNECTIONS: usize = 128;
const MAX_FILES: usize = 2000;
const MAX_FILE: u64 = 512 << 20;

const OFFLINE: Error = Error::Friends("não foi possível conectar ao amigo; ele pode estar offline");
const CLOSED: Error = Error::Friends("o mundo do amigo foi fechado");

/// Como a pessoa aparece para os amigos.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub name: String,
    pub uuid: Option<String>,
}

impl Card {
    /// O que vem do outro lado não é confiável.
    fn clean(self) -> Self {
        let uuid = |uuid: &String| uuid.len() == 32 && uuid.bytes().all(|b| b.is_ascii_hexdigit());
        Self {
            name: short(&self.name),
            uuid: self.uuid.filter(uuid),
        }
    }
}

fn short(text: &str) -> String {
    let visible = text.chars().filter(|c| !c.is_control());
    let text: String = visible.take(48).collect();
    text.trim().to_owned()
}

/// Mundo aberto para LAN por um amigo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct World {
    /// Identificador da instância no computador dele.
    pub id: String,
    /// Nome da instância.
    pub name: String,
    pub minecraft: String,
    pub loader: Option<Loader>,
    pub mods: usize,
    /// Igual em instâncias com os mesmos mods.
    pub print: String,
}

impl World {
    fn clean(mut self) -> Self {
        self.name = short(&self.name);
        self
    }
}

/// Mod oferecido a quem quer entrar no mundo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedFile {
    pub name: String,
    pub sha1: String,
    pub size: u64,
}

impl SharedFile {
    /// Só mods, sem pastas nem nomes que escapem da instância.
    pub(crate) fn valid(&self) -> bool {
        let plain = |c: char| !c.is_control() && c != '/' && c != '\\';
        self.name.len() <= 200
            && self.name.ends_with(".jar")
            && !self.name.starts_with('.')
            && self.name.chars().all(plain)
            && self.sha1.len() == 40
            && self.sha1.bytes().all(|b| b.is_ascii_hexdigit())
            && self.size <= MAX_FILE
    }
}

/// O mundo que está aberto neste computador.
pub struct Hosted {
    pub world: World,
    pub port: u16,
    pub files: Vec<(SharedFile, PathBuf)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bond {
    Friend,
    /// Pedido enviado, ainda sem resposta.
    Sent,
    /// Pedido recebido.
    Received,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Contact {
    id: String,
    #[serde(flatten)]
    card: Card,
    bond: Bond,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    enabled: bool,
    /// Conecta só pelo retransmissor, para os amigos não verem o IP.
    hide_ip: bool,
    key: Option<String>,
    contacts: Vec<Contact>,
    /// Removidos e recusados, que não podem pedir de novo.
    refused: Vec<String>,
}

impl Saved {
    fn find(&mut self, id: &str) -> Option<&mut Contact> {
        self.contacts.iter_mut().find(|contact| contact.id == id)
    }
}

struct Seen {
    at: Instant,
    world: Option<World>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Friend {
    pub id: String,
    pub name: String,
    pub uuid: Option<String>,
    pub bond: Bond,
    pub online: bool,
    pub world: Option<World>,
}

/// O que a interface mostra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct View {
    pub enabled: bool,
    pub hide_ip: bool,
    pub code: Option<String>,
    pub friends: Vec<Friend>,
    /// Instância cujo mundo está aberto para os amigos.
    pub hosting: Option<String>,
    pub packs: Vec<PackView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Changed,
    Request(String),
    Accepted(String),
    /// Um amigo abriu um mundo.
    Opened(String),
    /// Um amigo está entrando no mundo aberto aqui.
    Joined(String),
    /// Chegou uma versão nova de um modpack compartilhado.
    Pack,
}

#[derive(Serialize, Deserialize)]
enum Ask {
    Hello {
        card: Card,
        world: Option<World>,
    },
    Remove,
    Files,
    File(String),
    Join,
    /// Pergunta por uma versão mais nova do modpack.
    Pack {
        pack: String,
        revision: u64,
        /// Outros participantes que estão online.
        peers: Vec<String>,
    },
    /// Entrega uma versão mais nova.
    Offer {
        pack: String,
        signed: Signed,
    },
    PackFile {
        pack: String,
        sha1: String,
    },
}

impl Ask {
    fn is_pack(&self) -> bool {
        matches!(
            self,
            Self::Pack { .. } | Self::Offer { .. } | Self::PackFile { .. }
        )
    }
}

#[derive(Serialize, Deserialize)]
enum Answer {
    Hello {
        card: Card,
        world: Option<World>,
    },
    Pending,
    Files(Vec<SharedFile>),
    Pack {
        revision: u64,
        /// Só quando é mais nova que a de quem perguntou.
        signed: Option<Signed>,
        peers: Vec<String>,
    },
    /// Os bytes vêm em seguida.
    Ready,
    Refused,
}

type Me = Box<dyn Fn() -> Card + Send + Sync>;
type Notify = Box<dyn Fn(Event) + Send + Sync>;
type Network = Box<dyn Fn() -> Builder + Send + Sync>;

struct Inner {
    path: PathBuf,
    me: Me,
    notify: Notify,
    network: Network,
    /// Para os modpacks compartilhados, sem revelar o IP.
    hidden: Network,
    saved: Mutex<Saved>,
    seen: Mutex<HashMap<String, Seen>>,
    hosted: Mutex<Option<Hosted>>,
    packs: Mutex<Packs>,
    active: tokio::sync::Mutex<Option<JoinHandle<()>>>,
    endpoint: Mutex<Option<Endpoint>>,
    packs_active: tokio::sync::Mutex<Option<JoinHandle<()>>>,
    packs_endpoint: Mutex<Option<Endpoint>>,
}

#[derive(Clone)]
pub struct Friends(Arc<Inner>);

/// Entrada local para o mundo do amigo. Fecha quando é descartada.
pub struct Tunnel {
    pub port: u16,
    task: JoinHandle<()>,
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Servidores públicos do iroh, para encontrar o amigo e, se preciso,
/// retransmitir.
fn public_network() -> Builder {
    Endpoint::builder(presets::N0)
        .ca_tls_config(CaTlsConfig::system())
        .proxy_from_env()
}

/// Só pelo retransmissor: quem está do outro lado nunca vê o IP.
fn hidden_network() -> Builder {
    public_network()
        .clear_ip_transports()
        .addr_filter(AddrFilter::relay_only())
}

impl Friends {
    pub fn new(path: PathBuf, me: Me, notify: Notify) -> Result<Self> {
        Self::with(
            path,
            me,
            notify,
            Box::new(public_network),
            Box::new(hidden_network),
        )
    }

    fn with(
        path: PathBuf,
        me: Me,
        notify: Notify,
        network: Network,
        hidden: Network,
    ) -> Result<Self> {
        let saved = files::read_or_default(&path)?;
        let packs = Packs::new(files::read_or_default(&path.with_file_name("packs.json"))?);
        Ok(Self(Arc::new(Inner {
            path,
            me,
            notify,
            network,
            hidden,
            saved: Mutex::new(saved),
            seen: Mutex::default(),
            hosted: Mutex::default(),
            packs: Mutex::new(packs),
            active: tokio::sync::Mutex::default(),
            endpoint: Mutex::default(),
            packs_active: tokio::sync::Mutex::default(),
            packs_endpoint: Mutex::default(),
        })))
    }

    pub fn enabled(&self) -> bool {
        self.saved().enabled
    }

    pub fn view(&self) -> View {
        let packs = self.packs();
        let saved = self.saved();
        let seen = self.0.seen.lock().unwrap();
        let hosted = self.0.hosted.lock().unwrap();
        View {
            enabled: saved.enabled,
            hide_ip: saved.hide_ip,
            code: secret(&saved).map(|key| code_of(key.public())),
            friends: saved
                .contacts
                .iter()
                .map(|Contact { id, card, bond }| {
                    let seen = seen
                        .get(id)
                        .filter(|seen| *bond == Bond::Friend && seen.at.elapsed() < FRESH);
                    Friend {
                        id: id.clone(),
                        name: card.name.clone(),
                        uuid: card.uuid.clone(),
                        bond: *bond,
                        online: seen.is_some(),
                        world: seen.and_then(|seen| seen.world.clone()),
                    }
                })
                .collect(),
            hosting: hosted.as_ref().map(|hosted| hosted.world.id.clone()),
            packs,
        }
    }

    /// Fica visível para os amigos, agora e nas próximas aberturas.
    pub async fn enable(&self) -> Result<()> {
        self.change(|saved| {
            saved.enabled = true;
            if secret(saved).is_none() {
                saved.key = Some(hex(&SecretKey::generate().to_bytes()));
            }
        })?;
        self.start().await?;
        self.tell(Event::Changed);
        Ok(())
    }

    pub async fn disable(&self) -> Result<()> {
        self.change(|saved| saved.enabled = false)?;
        self.stop().await;
        self.tell(Event::Changed);
        Ok(())
    }

    /// Troca entre a conexão direta e a que não revela o IP. Quem está em um
    /// mundo pela conexão atual é desconectado.
    pub async fn hide_ip(&self, hide: bool) -> Result<()> {
        if self.saved().hide_ip == hide {
            return Ok(());
        }
        self.change(|saved| saved.hide_ip = hide)?;
        self.stop().await;
        self.start().await?;
        self.tell(Event::Changed);
        Ok(())
    }

    /// Conecta, se o recurso está ativado.
    pub async fn start(&self) -> Result<()> {
        let mut active = self.0.active.lock().await;
        let (key, network) = {
            let saved = self.saved();
            let network = if saved.hide_ip {
                &self.0.hidden
            } else {
                &self.0.network
            };
            (secret(&saved).filter(|_| saved.enabled), network)
        };
        let (Some(key), None) = (key, active.as_ref()) else {
            return Ok(());
        };
        let endpoint = network()
            .secret_key(key)
            .alpns(vec![ALPN.to_vec()])
            .bind()
            .await
            .map_err(|_| Error::Friends("não foi possível iniciar a conexão com os amigos"))?;
        *self.0.endpoint.lock().unwrap() = Some(endpoint.clone());
        let friends = self.clone();
        *active = Some(tokio::spawn(
            async move { friends.serve(endpoint, false).await },
        ));
        Ok(())
    }

    pub async fn stop(&self) {
        let mut active = self.0.active.lock().await;
        let endpoint = self.0.endpoint.lock().unwrap().take();
        if let Some(endpoint) = endpoint {
            endpoint.close().await;
        }
        if let Some(task) = active.take() {
            task.abort();
        }
        self.0.seen.lock().unwrap().clear();
    }

    /// Envia um pedido de amizade.
    pub async fn add(&self, code: &str) -> Result<()> {
        let id = parse_code(code)?;
        let name = id.to_string();
        self.change(|saved| {
            if secret(saved).is_some_and(|key| key.public() == id) {
                return Err(Error::Friends("este é o seu próprio código"));
            }
            saved.refused.retain(|refused| *refused != name);
            if let Some(contact) = saved.find(&name) {
                if contact.bond == Bond::Received {
                    contact.bond = Bond::Friend;
                }
                return Ok(());
            }
            if saved.contacts.len() >= MAX_FRIENDS {
                return Err(Error::Friends("a lista de amigos está cheia"));
            }
            saved.contacts.push(Contact {
                id: name.clone(),
                card: Card::default(),
                bond: Bond::Sent,
            });
            Ok(())
        })??;
        self.tell(Event::Changed);
        self.greet(&name).await;
        Ok(())
    }

    pub async fn accept(&self, id: &str) -> Result<()> {
        self.change(|saved| {
            if let Some(contact) = saved.find(id) {
                contact.bond = Bond::Friend;
            }
        })?;
        self.tell(Event::Changed);
        self.greet(id).await;
        Ok(())
    }

    /// Remove um amigo, ou recusa ou cancela um pedido.
    pub async fn remove(&self, id: &str) -> Result<()> {
        let known = self.change(|saved| {
            let index = saved.contacts.iter().position(|contact| contact.id == id)?;
            let contact = saved.contacts.remove(index);
            if contact.bond != Bond::Sent {
                saved.refused.push(id.to_owned());
                let extra = saved.refused.len().saturating_sub(MAX_REFUSED);
                saved.refused.drain(..extra);
            }
            Some(contact)
        })?;
        self.0.seen.lock().unwrap().remove(id);
        self.tell(Event::Changed);
        if known.is_some_and(|contact| contact.bond != Bond::Received) {
            // Se ele estiver offline, descobre no próximo contato.
            let _ = self.ask(id, &Ask::Remove).await;
        }
        Ok(())
    }

    /// Mostra um mundo aos amigos.
    pub async fn host(&self, hosted: Hosted) {
        *self.0.hosted.lock().unwrap() = Some(hosted);
        self.tell(Event::Changed);
        self.refresh().await;
    }

    /// Avisa que o mundo da instância foi fechado.
    pub async fn unhost(&self, instance: &str) {
        {
            let mut hosted = self.0.hosted.lock().unwrap();
            if hosted.as_ref().is_none_or(|one| one.world.id != instance) {
                return;
            }
            *hosted = None;
        }
        self.tell(Event::Changed);
        self.refresh().await;
    }

    /// Pergunta a todos como estão e conta como este computador está.
    pub async fn refresh(&self) {
        if self.0.endpoint.lock().unwrap().is_none() {
            return;
        }
        let ids: Vec<String> = self
            .saved()
            .contacts
            .iter()
            .filter(|contact| contact.bond != Bond::Received)
            .map(|contact| contact.id.clone())
            .collect();
        let before = self.view();
        join_all(ids.iter().map(|id| self.greet(id))).await;
        if self.view() != before {
            self.tell(Event::Changed);
        }
    }

    /// Mods do mundo aberto pelo amigo.
    pub async fn files(&self, id: &str) -> Result<Vec<SharedFile>> {
        let (answer, _) = self.ask(id, &Ask::Files).await?;
        let Answer::Files(files) = answer else {
            return Err(CLOSED);
        };
        if files.len() > MAX_FILES || !files.iter().all(SharedFile::valid) {
            return Err(Error::Friends("a lista de mods do amigo é inválida"));
        }
        Ok(files)
    }

    /// Recebe um mod do amigo e confere o conteúdo.
    pub async fn receive(&self, id: &str, file: &SharedFile, target: &Path) -> Result<()> {
        let (answer, stream) = self.ask(id, &Ask::File(file.sha1.clone())).await?;
        if !matches!(answer, Answer::Ready) {
            return Err(CLOSED);
        }
        store(stream, file, target).await
    }

    /// Abre uma porta neste computador que leva ao mundo do amigo.
    pub async fn join(&self, id: &str) -> Result<Tunnel> {
        self.hello(id).await?;
        let open = self
            .0
            .seen
            .lock()
            .unwrap()
            .get(id)
            .map(|seen| seen.world.is_some());
        if open != Some(true) {
            return Err(CLOSED);
        }
        let failed = |_| Error::Friends("não foi possível abrir a conexão com o mundo");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(failed)?;
        let port = listener.local_addr().map_err(failed)?.port();
        let (friends, id) = (self.clone(), id.to_owned());
        let task = tokio::spawn(async move {
            // Descartar o conjunto encerra as conexões em andamento.
            let mut open = JoinSet::new();
            while let Ok((game, _)) = listener.accept().await {
                while open.try_join_next().is_some() {}
                let (friends, id) = (friends.clone(), id.clone());
                open.spawn(async move {
                    if let Ok((Answer::Ready, stream)) = friends.ask(&id, &Ask::Join).await {
                        pipe(game, stream.send, stream.recv).await;
                    }
                });
            }
        });
        Ok(Tunnel { port, task })
    }

    fn saved(&self) -> MutexGuard<'_, Saved> {
        self.0.saved.lock().unwrap()
    }

    fn change<T>(&self, change: impl FnOnce(&mut Saved) -> T) -> Result<T> {
        let mut saved = self.saved();
        let result = change(&mut saved);
        save(&self.0.path, &*saved)?;
        Ok(result)
    }

    fn tell(&self, event: Event) {
        (self.0.notify)(event);
    }

    fn card(&self) -> (Card, Option<World>) {
        let hosted = self.0.hosted.lock().unwrap();
        let world = hosted.as_ref().map(|hosted| hosted.world.clone());
        drop(hosted);
        ((self.0.me)(), world)
    }

    /// Anota o que o amigo contou de si.
    fn note(&self, id: &str, card: Card, world: Option<World>) {
        let card = card.clean();
        let name = card.name.clone();
        let _ = self.change(|saved| {
            if let Some(contact) = saved.find(id) {
                contact.card = card;
            }
        });
        let seen = Seen {
            at: Instant::now(),
            world: world.map(World::clean),
        };
        let opened = seen.world.is_some();
        let before = self.0.seen.lock().unwrap().insert(id.to_owned(), seen);
        if opened && before.is_none_or(|seen| seen.world.is_none()) {
            self.tell(Event::Opened(name));
        }
    }

    async fn greet(&self, id: &str) {
        let asked = Instant::now();
        if self.hello(id).await.is_err() {
            let mut seen = self.0.seen.lock().unwrap();
            // Ele pode ter falado conosco enquanto a pergunta se perdia.
            if seen.get(id).is_some_and(|seen| seen.at < asked) {
                seen.remove(id);
            }
        }
    }

    async fn hello(&self, id: &str) -> Result<()> {
        let (card, world) = self.card();
        let (answer, _) = self.ask(id, &Ask::Hello { card, world }).await?;
        let bond = match answer {
            Answer::Hello { .. } => Bond::Friend,
            // Ele ainda não aceitou, ou desfez a amizade.
            Answer::Pending => Bond::Sent,
            _ => return Err(OFFLINE),
        };
        let current = self.saved().find(id).map(|contact| contact.bond);
        match current {
            // Removido enquanto a resposta vinha.
            None | Some(Bond::Received) => return Ok(()),
            Some(current) if current != bond => {
                self.change(|saved| saved.find(id).map(|contact| contact.bond = bond))?;
            }
            Some(_) => {}
        }
        if let Answer::Hello { card, world } = answer {
            let name = short(&card.name);
            self.note(id, card, world);
            if current == Some(Bond::Sent) {
                self.tell(Event::Accepted(name));
            }
        } else {
            self.0.seen.lock().unwrap().remove(id);
        }
        Ok(())
    }

    /// Faz um pedido em uma conexão nova.
    async fn ask(&self, id: &str, ask: &Ask) -> Result<(Answer, Stream)> {
        let endpoint = if ask.is_pack() {
            let endpoint = self.0.packs_endpoint.lock().unwrap().clone();
            endpoint.ok_or(OFFLINE)?
        } else {
            let endpoint = self.0.endpoint.lock().unwrap().clone();
            endpoint.ok_or(Error::Friends("a conexão com os amigos está desativada"))?
        };
        let id: EndpointId = id.parse().map_err(|_| OFFLINE)?;
        let work = async {
            let connection = endpoint.connect(id, ALPN).await.ok()?;
            let (mut send, mut recv) = connection.open_bi().await.ok()?;
            write(&mut send, ask).await?;
            let answer = read(&mut recv).await?;
            Some((
                answer,
                Stream {
                    send,
                    recv,
                    _connection: connection,
                },
            ))
        };
        timeout(REPLY, work).await.ok().flatten().ok_or(OFFLINE)
    }

    async fn serve(&self, endpoint: Endpoint, packs: bool) {
        let limit = Arc::new(Semaphore::new(MAX_CONNECTIONS));
        let mut open = JoinSet::new();
        while let Some(incoming) = endpoint.accept().await {
            while open.try_join_next().is_some() {}
            let Ok(permit) = limit.clone().try_acquire_owned() else {
                incoming.refuse();
                continue;
            };
            let friends = self.clone();
            open.spawn(async move {
                let _permit = permit;
                friends.attend(incoming, packs).await;
            });
        }
    }

    /// Atende um pedido por conexão.
    async fn attend(&self, incoming: Incoming, packs: bool) -> Option<()> {
        let connection = timeout(REPLY, incoming).await.ok()?.ok()?;
        let id = connection.remote_id().to_string();
        let (mut send, mut recv) = timeout(REPLY, connection.accept_bi()).await.ok()?.ok()?;
        let ask: Ask = timeout(REPLY, read(&mut recv)).await.ok()??;
        // Cada identidade só atende os seus pedidos, para não serem ligadas.
        if packs || ask.is_pack() {
            if packs && ask.is_pack() {
                self.attend_pack(&id, ask, &mut send).await?;
            } else {
                write(&mut send, &Answer::Refused).await?;
            }
            finish(&mut send).await;
            return Some(());
        }
        let friend = {
            let mut saved = self.saved();
            saved.find(&id).is_some_and(|one| one.bond == Bond::Friend)
        };
        match ask {
            Ask::Hello { card, world } => {
                let answer = self.greeted(&id, card, world);
                write(&mut send, &answer).await?;
            }
            Ask::Remove => {
                let removed = self.change(|saved| {
                    let before = saved.contacts.len();
                    saved.contacts.retain(|contact| contact.id != id);
                    saved.contacts.len() != before
                });
                write(&mut send, &Answer::Ready).await?;
                if removed.unwrap_or(false) {
                    self.0.seen.lock().unwrap().remove(&id);
                    self.tell(Event::Changed);
                }
            }
            Ask::Files if friend => {
                let files = self.0.hosted.lock().unwrap().as_ref().map(|hosted| {
                    let files = hosted.files.iter().map(|(file, _)| file.clone());
                    files.collect()
                });
                let answer = files.map_or(Answer::Refused, Answer::Files);
                write(&mut send, &answer).await?;
            }
            Ask::File(sha1) if friend => {
                let path = self.0.hosted.lock().unwrap().as_ref().and_then(|hosted| {
                    let mut files = hosted.files.iter();
                    Some(files.find(|(file, _)| file.sha1 == sha1)?.1.clone())
                });
                send_file(path, &mut send).await?;
            }
            Ask::Join if friend => {
                let port = self.0.hosted.lock().unwrap().as_ref().map(|one| one.port);
                let world = match port {
                    Some(port) => TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.ok(),
                    None => None,
                };
                match world {
                    Some(world) => {
                        write(&mut send, &Answer::Ready).await?;
                        let name = self.saved().find(&id).map(|one| one.card.name.clone());
                        self.tell(Event::Joined(name.unwrap_or_default()));
                        pipe(world, send, recv).await;
                        return Some(());
                    }
                    None => write(&mut send, &Answer::Refused).await?,
                }
            }
            _ => write(&mut send, &Answer::Refused).await?,
        }
        finish(&mut send).await;
        Some(())
    }

    fn greeted(&self, id: &str, card: Card, world: Option<World>) -> Answer {
        let bond = self.saved().find(id).map(|contact| contact.bond);
        match bond {
            Some(Bond::Received) => Answer::Pending,
            Some(bond) => {
                let name = short(&card.name);
                if bond == Bond::Sent {
                    // Os dois se adicionaram, ou ele acaba de aceitar.
                    let accept = |saved: &mut Saved| {
                        if let Some(contact) = saved.find(id) {
                            contact.bond = Bond::Friend;
                        }
                    };
                    if self.change(accept).is_err() {
                        return Answer::Pending;
                    }
                }
                let before = self.view();
                self.note(id, card, world);
                if bond == Bond::Sent {
                    self.tell(Event::Accepted(name));
                } else if self.view() != before {
                    self.tell(Event::Changed);
                }
                let (card, world) = self.card();
                Answer::Hello { card, world }
            }
            None => {
                let card = card.clean();
                let name = card.name.clone();
                let added = self.change(|saved| {
                    let requests = saved.contacts.iter();
                    let requests = requests.filter(|one| one.bond == Bond::Received).count();
                    if requests >= MAX_REQUESTS || saved.refused.iter().any(|one| one == id) {
                        return false;
                    }
                    saved.contacts.push(Contact {
                        id: id.to_owned(),
                        card,
                        bond: Bond::Received,
                    });
                    true
                });
                if added.unwrap_or(false) {
                    self.tell(Event::Request(name));
                }
                Answer::Pending
            }
        }
    }
}

struct Stream {
    send: SendStream,
    recv: RecvStream,
    /// Descartar a conexão a encerra.
    _connection: Connection,
}

/// Liga uma conexão do jogo ao outro computador até um dos lados fechar.
async fn pipe(mut game: TcpStream, send: SendStream, recv: RecvStream) {
    let _ = game.set_nodelay(true);
    let mut remote = tokio::io::join(recv, send);
    let _ = tokio::io::copy_bidirectional(&mut game, &mut remote).await;
    let (_, mut send) = remote.into_inner();
    finish(&mut send).await;
}

/// Guarda um arquivo que está chegando, depois de conferir o conteúdo.
async fn store(mut stream: Stream, file: &SharedFile, target: &Path) -> Result<()> {
    let dir = target.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).at(dir)?;
    let temporary = target.with_extension("friend.tmp");
    let mut output = fs::File::create(&temporary).at(&temporary)?;
    let receive = async {
        let mut hash = Sha1::new();
        let mut left = file.size;
        let mut buffer = vec![0; 64 << 10];
        while left > 0 {
            let read = timeout(REPLY, stream.recv.read(&mut buffer)).await;
            let Ok(Ok(Some(read))) = read else {
                return Err(OFFLINE);
            };
            left = left.checked_sub(read as u64).ok_or(Error::TooBig)?;
            hash.update(&buffer[..read]);
            output.write_all(&buffer[..read]).at(&temporary)?;
        }
        if hex(&hash.finalize()) != file.sha1.to_lowercase() {
            return Err(Error::Friends("um mod chegou corrompido"));
        }
        fs::rename(&temporary, target).at(target)
    };
    receive.await.inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

/// Envia um arquivo, ou recusa se ele não existir.
async fn send_file(path: Option<PathBuf>, send: &mut SendStream) -> Option<()> {
    let file = match path {
        Some(path) => tokio::fs::File::open(path).await.ok(),
        None => None,
    };
    let Some(mut file) = file else {
        return write(send, &Answer::Refused).await;
    };
    write(send, &Answer::Ready).await?;
    tokio::io::copy(&mut file, send).await.ok()?;
    Some(())
}

/// Grava só para o próprio usuário: aqui ficam a chave dele e os convites.
fn save(path: &Path, value: &impl Serialize) -> Result<()> {
    files::write_json(path, value)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).at(path)
}

/// Espera o outro lado receber o que falta, sem esperar para sempre.
async fn finish(send: &mut SendStream) {
    let _ = send.finish();
    let _ = timeout(REPLY, send.stopped()).await;
}

async fn write(stream: &mut SendStream, value: &impl Serialize) -> Option<()> {
    let json = serde_json::to_vec(value).ok()?;
    stream.write_u32(json.len() as u32).await.ok()?;
    AsyncWriteExt::write_all(stream, &json).await.ok()
}

async fn read<T: DeserializeOwned>(stream: &mut RecvStream) -> Option<T> {
    let size = stream.read_u32().await.ok()? as usize;
    if size > MAX_MESSAGE {
        return None;
    }
    let mut json = vec![0; size];
    AsyncReadExt::read_exact(stream, &mut json).await.ok()?;
    serde_json::from_slice(&json).ok()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn secret(saved: &Saved) -> Option<SecretKey> {
    saved.key.as_ref()?.parse().ok()
}

fn code_of(id: EndpointId) -> String {
    format!("{PREFIX}{}", id.to_z32())
}

fn parse_code(code: &str) -> Result<EndpointId> {
    let code: String = code.split_whitespace().collect::<String>().to_lowercase();
    code.strip_prefix(PREFIX)
        .and_then(|code| EndpointId::from_z32(code).ok())
        .ok_or(Error::Friends("código inválido"))
}

/// Mensagem do próprio jogo em uma linha do log, sem a hora, a thread e o
/// nível. Texto do chat não conta, porque outra pessoa o escreve.
pub(crate) fn game_message(line: &str) -> Option<&str> {
    let mut rest = line.strip_prefix('[')?;
    loop {
        let (group, after) = rest.split_once(']')?;
        if group == "CHAT" {
            return None;
        }
        let after = after.strip_prefix(':').unwrap_or(after).trim_start();
        match after.strip_prefix('[') {
            Some(next) => rest = next,
            None => return Some(after),
        }
    }
}

/// Porta do mundo aberto para LAN, se a linha do log disser.
pub fn lan_port(line: &str) -> Option<u16> {
    const MARKS: [&str; 3] = [
        // Até a 1.12, até a 26.1 e desde a 26.2.
        "Started on ",
        "Started serving on ",
        "Published LAN server on port ",
    ];
    let message = game_message(line)?;
    let port = MARKS.iter().find_map(|mark| message.strip_prefix(mark))?;
    port.trim().parse().ok().filter(|port| *port != 0)
}

/// Se a linha do log diz que o mundo foi fechado.
pub fn world_closed(line: &str) -> bool {
    game_message(line).is_some_and(|message| message.trim() == "Stopping server")
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::{RelayMode, address_lookup::memory::MemoryLookup};
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

    fn network(lookup: &MemoryLookup) -> Network {
        let addresses = lookup.clone();
        Box::new(move || {
            Endpoint::builder(presets::Minimal)
                .relay_mode(RelayMode::Disabled)
                .address_lookup(addresses.clone())
        })
    }

    pub(super) struct Person {
        pub friends: Friends,
        events: UnboundedReceiver<Event>,
        pub dir: tempfile::TempDir,
    }

    impl Person {
        pub async fn new(name: &'static str, lookup: &MemoryLookup) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let (send, events) = unbounded_channel();
            let friends = Friends::with(
                dir.path().join("friends.json"),
                Box::new(move || Card {
                    name: name.into(),
                    uuid: None,
                }),
                Box::new(move |event| drop(send.send(event))),
                network(lookup),
                network(lookup),
            )
            .unwrap();
            friends.enable().await.unwrap();
            friends.open_packs().await.unwrap();
            let person = Self {
                friends,
                events,
                dir,
            };
            person.show(lookup);
            person
        }

        fn show(&self, lookup: &MemoryLookup) {
            for endpoint in [&self.friends.0.endpoint, &self.friends.0.packs_endpoint] {
                let endpoint = endpoint.lock().unwrap().clone().unwrap();
                lookup.set_endpoint_info(endpoint.addr());
            }
        }

        pub async fn leave_network(&self) {
            self.friends.stop().await;
            self.friends.close_packs().await;
        }

        /// Volta a ficar online depois de `leave_network`.
        pub async fn restart(&self, lookup: &MemoryLookup) {
            self.friends.start().await.unwrap();
            self.friends.open_packs().await.unwrap();
            self.show(lookup);
        }

        fn code(&self) -> String {
            self.friends.view().code.unwrap()
        }

        pub fn bonds(&self) -> Vec<(String, Bond, bool)> {
            let friends = self.friends.view().friends.into_iter();
            friends.map(|f| (f.name, f.bond, f.online)).collect()
        }

        pub fn events(&mut self) -> Vec<Event> {
            std::iter::from_fn(|| self.events.try_recv().ok())
                .filter(|event| *event != Event::Changed)
                .collect()
        }
    }

    fn world(id: &str, mods: usize) -> World {
        World {
            id: id.into(),
            name: "Vila".into(),
            minecraft: "1.21.1".into(),
            loader: None,
            mods,
            print: String::new(),
        }
    }

    #[tokio::test]
    async fn a_request_becomes_a_friendship_and_ends() {
        let lookup = MemoryLookup::new();
        let mut ana = Person::new("Ana", &lookup).await;
        let mut leo = Person::new("Leo\n", &lookup).await;
        let id = |person: &Person| parse_code(&person.code()).unwrap().to_string();

        assert!(ana.friends.add("tri-abc").await.is_err());
        assert!(ana.friends.add(&ana.code()).await.is_err());
        ana.friends.add(&format!(" {} ", leo.code())).await.unwrap();
        assert_eq!(ana.bonds(), [(String::new(), Bond::Sent, false)]);
        assert_eq!(leo.bonds(), [("Ana".into(), Bond::Received, false)]);
        assert_eq!(leo.events(), [Event::Request("Ana".into())]);
        // Enquanto o pedido espera, nada do outro lado aparece.
        assert!(ana.friends.files(&id(&leo)).await.is_err());
        ana.friends.refresh().await;
        assert!(leo.events().is_empty());

        leo.friends.accept(&id(&ana)).await.unwrap();
        assert_eq!(ana.bonds(), [("Leo".into(), Bond::Friend, true)]);
        assert_eq!(leo.bonds(), [("Ana".into(), Bond::Friend, true)]);
        assert_eq!(ana.events(), [Event::Accepted("Leo".into())]);

        leo.friends.remove(&id(&ana)).await.unwrap();
        assert!(ana.bonds().is_empty() && leo.bonds().is_empty());
        // Quem foi removido não consegue pedir de novo.
        ana.friends.add(&leo.code()).await.unwrap();
        assert!(leo.bonds().is_empty() && leo.events().is_empty());

        let file = leo.dir.path().join("friends.json");
        let mode = fs::metadata(file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_address_can_be_hidden_from_friends() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("friends.json");
        let open = || {
            let me = Box::new(|| Card {
                name: "Ana".into(),
                uuid: None,
            });
            Friends::new(path.clone(), me, Box::new(|_| ())).unwrap()
        };
        let sockets = |friends: &Friends| {
            let endpoint = friends.0.endpoint.lock().unwrap().clone().unwrap();
            endpoint.bound_sockets().len()
        };
        let friends = open();
        friends.enable().await.unwrap();
        let code = friends.view().code;
        assert!(sockets(&friends) > 0);
        friends.hide_ip(true).await.unwrap();
        assert_eq!(sockets(&friends), 0);
        // O código não muda, e a escolha vale nas próximas aberturas.
        assert_eq!(friends.view().code, code);
        friends.stop().await;
        let friends = open();
        friends.start().await.unwrap();
        assert!(friends.view().hide_ip);
        assert_eq!(sockets(&friends), 0);
        friends.stop().await;
    }

    #[tokio::test]
    async fn friends_enter_the_world_and_receive_mods() {
        let lookup = MemoryLookup::new();
        let mut ana = Person::new("Ana", &lookup).await;
        let mut leo = Person::new("Leo", &lookup).await;
        let stranger = Person::new("Zé", &lookup).await;
        let leo_id = parse_code(&leo.code()).unwrap().to_string();
        ana.friends.add(&leo.code()).await.unwrap();
        // Pedir de volta equivale a aceitar.
        leo.friends.add(&ana.code()).await.unwrap();
        ana.events();
        assert!(ana.friends.join(&leo_id).await.is_err());

        leo.events();
        // Um "jogo" que devolve o que recebe.
        let game = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = game.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut player, _)) = game.accept().await {
                tokio::spawn(async move {
                    let (mut read, mut write) = player.split();
                    tokio::io::copy(&mut read, &mut write).await
                });
            }
        });
        let bytes: Vec<u8> = (0..300_000_u32).map(|n| n as u8).collect();
        let path = leo.dir.path().join("mod.jar");
        fs::write(&path, &bytes).unwrap();
        let file = SharedFile {
            name: "mod.jar".into(),
            sha1: hex(&Sha1::digest(&bytes)),
            size: bytes.len() as u64,
        };
        let hosted = Hosted {
            world: world("vila", 1),
            port,
            files: vec![(file.clone(), path.clone())],
        };
        leo.friends.host(hosted).await;
        assert_eq!(ana.events(), [Event::Opened("Leo".into())]);
        assert_eq!(ana.friends.view().friends[0].world, Some(world("vila", 1)));

        assert_eq!(
            ana.friends.files(&leo_id).await.unwrap(),
            std::slice::from_ref(&file)
        );
        let target = ana.dir.path().join("store/mod");
        ana.friends.receive(&leo_id, &file, &target).await.unwrap();
        assert_eq!(fs::read(&target).unwrap(), bytes);
        // Um arquivo trocado no caminho é recusado.
        fs::write(&path, vec![0; bytes.len()]).unwrap();
        let other = ana.dir.path().join("store/outro");
        assert!(ana.friends.receive(&leo_id, &file, &other).await.is_err());
        assert!(!other.exists() && !other.with_extension("friend.tmp").exists());

        let tunnel = ana.friends.join(&leo_id).await.unwrap();
        let connect = || TcpStream::connect((Ipv4Addr::LOCALHOST, tunnel.port));
        let mut players = [connect().await.unwrap(), connect().await.unwrap()];
        for player in &mut players {
            let (mut read, mut write) = player.split();
            let send = async {
                write.write_all(&bytes).await.unwrap();
                write.shutdown().await.unwrap();
            };
            let mut back = Vec::new();
            let (_, received) = tokio::join!(send, read.read_to_end(&mut back));
            received.unwrap();
            assert_eq!(back, bytes);
        }
        assert_eq!(leo.events(), vec![Event::Joined("Ana".into()); 2]);

        // Quem não é amigo não entra nem vê os mods.
        assert!(matches!(
            stranger.friends.ask(&leo_id, &Ask::Join).await,
            Ok((Answer::Refused, _))
        ));
        assert!(stranger.friends.files(&leo_id).await.is_err());

        leo.friends.unhost("outra").await;
        assert!(leo.friends.view().hosting.is_some());
        leo.friends.unhost("vila").await;
        assert_eq!(ana.friends.view().friends[0].world, None);
        assert!(ana.friends.files(&leo_id).await.is_err());
        let mut late = connect().await.unwrap();
        assert_eq!(late.read(&mut [0; 8]).await.unwrap_or(0), 0);

        leo.friends.disable().await.unwrap();
        ana.friends.refresh().await;
        assert!(!ana.friends.view().friends[0].online);
    }

    #[test]
    fn finds_the_port_only_in_game_messages() {
        for line in [
            "[10:00:00] [Server thread/INFO]: Started on 54321",
            "[10:00:00] [Render thread/INFO]: Started serving on 54321",
            "[10:00:00] [Render thread/INFO] [minecraft/IntegratedServer]: Started serving on 54321",
            "[10:00:00] [Render thread/INFO]: Published LAN server on port 54321",
            "[Render thread/INFO] Started serving on 54321",
        ] {
            assert_eq!(lan_port(line), Some(54321), "{line}");
        }
        for line in [
            "[10:00:00] [Render thread/INFO]: [CHAT] <Zé> x]: Started serving on 22",
            "[Render thread/INFO] [CHAT] Started serving on 22",
            "[Render thread/INFO] [System] [CHAT] Started serving on 22",
            "[10:00:00] [Render thread/INFO]: Started serving on 0",
            "Started serving on 22",
        ] {
            assert_eq!(lan_port(line), None, "{line}");
        }
        assert!(world_closed(
            "[10:00:00] [Server thread/INFO]: Stopping server"
        ));
        assert!(!world_closed(
            "[10:00:00] [Render thread/INFO]: [CHAT] ]: Stopping server"
        ));
    }

    #[test]
    fn refuses_files_outside_the_mods_folder() {
        let file = |name: &str| SharedFile {
            name: name.into(),
            sha1: "a".repeat(40),
            size: 1,
        };
        assert!(file("sodium-0.8.jar").valid());
        for name in ["../a.jar", "a/b.jar", "a\\b.jar", ".jar", "a.sh", "a\n.jar"] {
            assert!(!file(name).valid(), "{name:?}");
        }
    }
}
