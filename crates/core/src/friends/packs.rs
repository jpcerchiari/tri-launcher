//! Modpacks compartilhados: uma pessoa altera, e os outros recebem.
//!
//! Cada versão é assinada por quem criou o modpack, e qualquer participante a
//! repassa. Assim ela chega mesmo com o dono offline, e ninguém no caminho
//! consegue trocá-la. O identificador do modpack só é conhecido por quem
//! recebeu o convite.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use futures_util::{
    future::join_all,
    stream::{FuturesUnordered, StreamExt},
};
use iroh::{EndpointId, SecretKey, Signature, endpoint::SendStream};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use tokio::time::timeout;

use super::{
    ALPN, Answer, Ask, Event, FRESH, Friends, MAX_FILES, OFFLINE, REPLY, SharedFile, Stream, hex,
    save, store, write,
};
use crate::{
    Error, Result,
    content::{MAX_CODE, sealed, unsealed},
};

const INVITE: &str = "tris1";
const ID_BYTES: usize = 16;
const KEY_BYTES: usize = 32;
/// Separa estas assinaturas de qualquer outro uso da chave.
const PURPOSE: &str = "tri-launcher/pack/1\n";
const MAX_PEERS: usize = 64;
/// Consultados a cada rodada: os que estão online e alguns dos outros.
const ASK_ONLINE: usize = 24;
const ASK_OTHERS: usize = 8;
/// Quanto esperar pelo retransmissor. Os testes não usam nenhum.
const RELAY: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 6 });
/// Depois da primeira resposta a um convite, quanto esperar por outra mais nova.
const GRACE: Duration = Duration::from_secs(2);
/// Por quanto tempo um modpack encerrado ainda é avisado aos outros.
const KEEP_CLOSED: u64 = 30 * 24 * 60 * 60;

const BAD_INVITE: Error = Error::ShareCode("convite inválido; copie-o novamente por inteiro");
const NOBODY: Error = Error::ShareCode(
    "não foi possível conectar ao modpack; quem enviou o convite precisa estar com o launcher aberto",
);

/// Uma versão do modpack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub pack: String,
    /// Sempre cresce; é a hora da mudança, em segundos.
    pub revision: u64,
    /// O jogo e o conteúdo do Modrinth, como em um código comum.
    pub code: String,
    /// Mods de fora do Modrinth, que cada pessoa precisa aprovar.
    pub files: Vec<SharedFile>,
    /// O dono parou de compartilhar.
    pub closed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Signed {
    body: String,
    signature: String,
}

impl Signed {
    fn open(&self, owner: EndpointId, pack: &str) -> Option<Manifest> {
        let bytes: Vec<u8> = (0..self.signature.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(self.signature.get(at..at + 2)?, 16).ok())
            .collect::<Option<_>>()?;
        let signature = Signature::try_from(bytes.as_slice()).ok()?;
        let message = format!("{PURPOSE}{}", self.body);
        owner.verify(message.as_bytes(), &signature).ok()?;
        let manifest: Manifest = serde_json::from_str(&self.body).ok()?;
        let valid = manifest.pack == pack
            && manifest.code.len() <= MAX_CODE
            && manifest.files.len() <= MAX_FILES
            && manifest.files.iter().all(SharedFile::valid);
        valid.then_some(manifest)
    }
}

/// O que este computador sabe de um modpack.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Record {
    pack: String,
    owner: String,
    /// Ausente depois que o modpack foi encerrado aqui.
    instance: Option<String>,
    signed: Option<Signed>,
    manifest: Option<Manifest>,
    /// Última versão instalada.
    applied: u64,
    /// SHA-1 dos arquivos que a pessoa aprovou.
    approved: Vec<String>,
    /// Onde estão os arquivos de fora do Modrinth, pelo SHA-1.
    paths: HashMap<String, PathBuf>,
    /// Outros participantes já vistos, além do dono.
    peers: Vec<String>,
    /// Do conteúdo na última publicação; só o dono usa.
    print: String,
    left_out: Vec<String>,
}

impl Record {
    fn revision(&self) -> u64 {
        self.manifest.as_ref().map_or(0, |one| one.revision)
    }
}

/// O modpack compartilhado de uma instância.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PackView {
    pub instance: String,
    /// Criado neste computador.
    pub owner: bool,
    pub invite: String,
    /// Outros participantes online.
    pub online: usize,
    /// Quando foi a última mudança, em segundos.
    pub updated: Option<u64>,
    /// Arquivos que esperam a aprovação da pessoa.
    pub waiting: Vec<SharedFile>,
    /// Aprovados, mas sem ninguém online para enviá-los.
    pub missing: usize,
    /// Arquivos que não podem ser compartilhados.
    pub left_out: Vec<String>,
}

/// Um modpack de que ainda não se participa.
pub struct Invited {
    record: Record,
    pub manifest: Manifest,
}

/// Uma versão a instalar.
#[derive(Debug, Clone)]
pub struct Due {
    pub instance: String,
    pub manifest: Manifest,
    pub approved: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct SavedPacks {
    /// Diferente da chave de amigos, para uma não levar à outra.
    key: Option<String>,
    records: Vec<Record>,
}

#[derive(Default)]
pub(super) struct Packs {
    saved: SavedPacks,
    seen: HashMap<(String, String), Instant>,
    /// Avança a cada rodada, para alternar quem é procurado.
    round: usize,
}

struct Invite {
    owner: EndpointId,
    pack: String,
    via: Option<EndpointId>,
}

pub fn is_invite(code: &str) -> bool {
    code.trim_start().starts_with(INVITE)
}

fn invite_of(owner: EndpointId, pack: &str, me: EndpointId) -> Option<String> {
    let mut bytes = owner.as_bytes().to_vec();
    bytes.extend(
        (0..ID_BYTES).filter_map(|at| u8::from_str_radix(pack.get(at * 2..at * 2 + 2)?, 16).ok()),
    );
    if me != owner {
        bytes.extend(me.as_bytes());
    }
    Some(sealed(INVITE, bytes))
}

fn read_invite(code: &str) -> Result<Invite> {
    let bytes = unsealed(INVITE, code).ok_or(BAD_INVITE)?;
    let key = |bytes: &[u8]| -> Result<EndpointId> {
        let bytes: &[u8; KEY_BYTES] = bytes.try_into().map_err(|_| BAD_INVITE)?;
        EndpointId::from_bytes(bytes).map_err(|_| BAD_INVITE)
    };
    if bytes.len() < KEY_BYTES + ID_BYTES {
        return Err(BAD_INVITE);
    }
    let (owner, rest) = bytes.split_at(KEY_BYTES);
    let (pack, via) = rest.split_at(ID_BYTES);
    Ok(Invite {
        owner: key(owner)?,
        pack: hex(pack),
        via: if via.is_empty() {
            None
        } else {
            Some(key(via)?)
        },
    })
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

impl Friends {
    fn me(&self) -> Option<EndpointId> {
        self.packs_key().map(|key| key.public())
    }

    fn packs_key(&self) -> Option<SecretKey> {
        let packs = self.0.packs.lock().unwrap();
        packs.saved.key.as_ref()?.parse().ok()
    }

    /// Conecta, se este computador participa de algum modpack.
    pub async fn start_packs(&self) -> Result<()> {
        let any = !self.0.packs.lock().unwrap().saved.records.is_empty();
        if any { self.open_packs().await } else { Ok(()) }
    }

    pub(super) async fn open_packs(&self) -> Result<()> {
        let mut active = self.0.packs_active.lock().await;
        if active.is_some() {
            return Ok(());
        }
        let key = match self.packs_key() {
            Some(key) => key,
            None => {
                let key = SecretKey::generate();
                self.change_packs(|packs| packs.saved.key = Some(hex(&key.to_bytes())))?;
                key
            }
        };
        let endpoint = (self.0.hidden)()
            .secret_key(key)
            .alpns(vec![ALPN.to_vec()])
            .bind()
            .await
            .map_err(|_| Error::ShareCode("não foi possível iniciar a conexão"))?;
        *self.0.packs_endpoint.lock().unwrap() = Some(endpoint.clone());
        let friends = self.clone();
        *active = Some(tokio::spawn(async move {
            friends.serve(endpoint, true).await;
        }));
        Ok(())
    }

    /// Só dá para ser encontrado depois de escolher um retransmissor. Sem
    /// internet, segue mesmo assim, e a conexão se completa depois.
    async fn reach_relay(&self) {
        let endpoint = self.0.packs_endpoint.lock().unwrap().clone();
        if let Some(endpoint) = endpoint {
            let _ = timeout(RELAY, endpoint.online()).await;
        }
    }

    /// Um convite recém-criado leva alguns segundos para ser encontrado.
    async fn insist(&self, id: &str, ask: &Ask) -> Result<(Answer, Stream)> {
        let start = Instant::now();
        loop {
            let answer = self.ask(id, ask).await;
            if answer.is_ok() || start.elapsed() >= REPLY {
                return answer;
            }
            tokio::time::sleep(REPLY / 6).await;
        }
    }

    #[cfg(test)]
    pub(super) async fn close_packs(&self) {
        let mut active = self.0.packs_active.lock().await;
        let endpoint = self.0.packs_endpoint.lock().unwrap().take();
        if let Some(endpoint) = endpoint {
            endpoint.close().await;
        }
        if let Some(task) = active.take() {
            task.abort();
        }
        self.0.packs.lock().unwrap().seen.clear();
    }

    /// Muda os registros e os grava.
    fn change_packs<T>(&self, change: impl FnOnce(&mut Packs) -> T) -> Result<T> {
        let mut packs = self.0.packs.lock().unwrap();
        let result = change(&mut packs);
        save(&self.packs_path(), &packs.saved)?;
        Ok(result)
    }

    pub(super) fn packs_path(&self) -> PathBuf {
        self.0.path.with_file_name("packs.json")
    }

    pub(super) fn packs(&self) -> Vec<PackView> {
        let Some(me) = self.me() else {
            return Vec::new();
        };
        let packs = self.0.packs.lock().unwrap();
        let view = |record: &Record| {
            let owner: EndpointId = record.owner.parse().ok()?;
            let is_owner = owner == me;
            let online = packs
                .seen
                .iter()
                .filter(|((pack, _), at)| *pack == record.pack && at.elapsed() < FRESH);
            let files = record.manifest.iter().flat_map(|one| &one.files);
            let approved = |file: &&SharedFile| record.approved.contains(&file.sha1);
            let absent = |file: &&SharedFile| !record.paths.contains_key(&file.sha1);
            let others = files.filter(|_| !is_owner);
            Some(PackView {
                instance: record.instance.clone()?,
                owner: is_owner,
                invite: invite_of(owner, &record.pack, me)?,
                online: online.count(),
                updated: record.manifest.as_ref().map(|one| one.revision),
                waiting: others.clone().filter(|f| !approved(f)).cloned().collect(),
                missing: others.filter(approved).filter(absent).count(),
                left_out: record.left_out.clone(),
            })
        };
        packs.saved.records.iter().filter_map(view).collect()
    }

    /// Instâncias que este computador compartilha, com o resumo do que já foi
    /// publicado.
    pub fn owned(&self) -> Vec<(String, String)> {
        let me = self.me().map(|me| me.to_string());
        let packs = self.0.packs.lock().unwrap();
        packs
            .saved
            .records
            .iter()
            .filter(|record| Some(&record.owner) == me.as_ref())
            .filter_map(|record| Some((record.instance.clone()?, record.print.clone())))
            .collect()
    }

    /// Começa a compartilhar uma instância. `publish` manda o conteúdo.
    pub async fn share(&self, instance: &str) -> Result<()> {
        self.open_packs().await?;
        self.reach_relay().await;
        let owner = self.me().ok_or(OFFLINE)?;
        self.change_packs(|packs| {
            if packs.of(instance).is_none() {
                let random = SecretKey::generate().to_bytes();
                packs.saved.records.push(Record {
                    pack: hex(&random[..ID_BYTES]),
                    owner: owner.to_string(),
                    instance: Some(instance.to_owned()),
                    ..Record::default()
                });
            }
        })?;
        self.tell(Event::Changed);
        Ok(())
    }

    /// Assina o conteúdo atual, se ele mudou, e o envia a quem está online.
    pub async fn publish(
        &self,
        instance: &str,
        print: String,
        code: String,
        files: Vec<(SharedFile, PathBuf)>,
        left_out: Vec<String>,
    ) -> Result<bool> {
        let changed = self.change_packs(|packs| {
            let record = packs.of(instance)?;
            record.print = print;
            record.left_out = left_out;
            let (files, paths): (Vec<_>, HashMap<_, _>) = files
                .into_iter()
                .map(|(file, path)| (file.clone(), (file.sha1, path)))
                .unzip();
            record.paths = paths;
            let same = |old: &Manifest| old.code == code && old.files == files;
            if record.manifest.as_ref().is_some_and(same) {
                return None;
            }
            Some((record.pack.clone(), record.revision(), files))
        })?;
        let Some((pack, before, files)) = changed else {
            return Ok(false);
        };
        self.sign(Manifest {
            pack: pack.clone(),
            revision: now().max(before + 1),
            code,
            files,
            closed: false,
        })?;
        self.tell(Event::Changed);
        self.sync_pack(&pack).await;
        Ok(true)
    }

    fn sign(&self, manifest: Manifest) -> Result<()> {
        let key = self.packs_key().ok_or(OFFLINE)?;
        let body = serde_json::to_string(&manifest).expect("o modpack sempre vira JSON");
        let signature = key.sign(format!("{PURPOSE}{body}").as_bytes());
        self.change_packs(|packs| {
            if let Some(record) = packs.get(&manifest.pack) {
                record.signed = Some(Signed {
                    body,
                    signature: hex(&signature.to_bytes()),
                });
                record.manifest = Some(manifest);
            }
        })
    }

    /// Consulta um convite sem entrar.
    pub async fn open_invite(&self, code: &str) -> Result<Invited> {
        let invite = read_invite(code)?;
        self.open_packs().await?;
        self.reach_relay().await;
        let me = self.me();
        if self
            .0
            .packs
            .lock()
            .unwrap()
            .saved
            .records
            .iter()
            .any(|record| record.pack == invite.pack && record.instance.is_some())
        {
            return Err(Error::ShareCode("você já participa deste modpack"));
        }
        if me == Some(invite.owner) {
            return Err(Error::ShareCode("este modpack foi compartilhado por você"));
        }
        let owner = invite.owner.to_string();
        let sources = invite.via.into_iter().chain([invite.owner]);
        let ask = Ask::Pack {
            pack: invite.pack.clone(),
            revision: 0,
            peers: Vec::new(),
        };
        let mut asked: FuturesUnordered<_> = sources
            .filter(|id| Some(*id) != me)
            .map(|id| {
                let ask = &ask;
                async move { (id.to_string(), self.insist(&id.to_string(), ask).await) }
            })
            .collect();
        let mut best: Option<(Signed, Manifest)> = None;
        let mut known = Vec::new();
        loop {
            // O dono offline demora a falhar, e o convite já pode ter resposta.
            let wait = if best.is_some() { GRACE } else { Duration::MAX };
            let Ok(Some((id, answer))) = timeout(wait, asked.next()).await else {
                break;
            };
            let Ok((Answer::Pack { signed, peers, .. }, _)) = answer else {
                continue;
            };
            known.push(id);
            known.extend(peers);
            let Some(signed) = signed else { continue };
            let Some(manifest) = signed.open(invite.owner, &invite.pack) else {
                continue;
            };
            if best
                .as_ref()
                .is_none_or(|(_, one)| one.revision < manifest.revision)
            {
                best = Some((signed, manifest));
            }
        }
        let (signed, manifest) = best.ok_or(NOBODY)?;
        if manifest.closed {
            return Err(Error::ShareCode(
                "este modpack não está mais sendo compartilhado",
            ));
        }
        let mut record = Record {
            pack: invite.pack,
            owner,
            signed: Some(signed),
            manifest: Some(manifest.clone()),
            ..Record::default()
        };
        record.learn(known, me);
        Ok(Invited { record, manifest })
    }

    /// Passa a acompanhar o modpack em uma instância já criada com ele.
    pub fn follow(
        &self,
        invited: Invited,
        instance: &str,
        approved: Vec<String>,
        paths: HashMap<String, PathBuf>,
    ) -> Result<()> {
        let record = Record {
            instance: Some(instance.to_owned()),
            applied: invited.manifest.revision,
            approved,
            paths,
            ..invited.record
        };
        let pack = record.pack.clone();
        self.change_packs(|packs| {
            packs.saved.records.retain(|one| one.pack != pack);
            packs.saved.records.push(record);
        })?;
        self.tell(Event::Changed);
        self.spread(pack);
        Ok(())
    }

    /// Versões que ainda não foram instaladas, e as que têm arquivos aprovados
    /// por receber.
    pub fn due(&self) -> Vec<Due> {
        let me = self.me().map(|me| me.to_string());
        let packs = self.0.packs.lock().unwrap();
        packs
            .saved
            .records
            .iter()
            .filter(|record| Some(&record.owner) != me.as_ref())
            .filter_map(|record| {
                let manifest = record.manifest.as_ref()?;
                let incomplete = manifest.files.iter().any(|file| {
                    record.approved.contains(&file.sha1) && !record.paths.contains_key(&file.sha1)
                });
                let someone = packs
                    .seen
                    .iter()
                    .any(|((pack, _), at)| *pack == record.pack && at.elapsed() < FRESH);
                (manifest.revision > record.applied || incomplete && someone).then_some(())?;
                Some(Due {
                    instance: record.instance.clone()?,
                    manifest: manifest.clone(),
                    approved: record.approved.clone(),
                })
            })
            .collect()
    }

    /// Anota que a versão foi instalada. `paths` são os arquivos já recebidos.
    pub fn applied(&self, due: &Due, paths: HashMap<String, PathBuf>) -> Result<()> {
        self.change_packs(|packs| {
            if let Some(record) = packs.get(&due.manifest.pack) {
                record.applied = record.applied.max(due.manifest.revision);
                record.paths = paths;
                // Um arquivo que voltar depois precisa de outra aprovação.
                let listed = |sha1: &String| {
                    let files = record.manifest.iter().flat_map(|one| &one.files);
                    files.into_iter().any(|file| file.sha1 == *sha1)
                };
                let kept = record.approved.iter().filter(|one| listed(one)).cloned();
                record.approved = kept.collect();
            }
        })?;
        self.tell(Event::Changed);
        Ok(())
    }

    /// Aceita os arquivos de fora do Modrinth que a pessoa viu.
    pub fn approve(&self, instance: &str, hashes: &[String]) -> Result<()> {
        self.change_packs(|packs| {
            if let Some(record) = packs.of(instance) {
                let new = hashes.iter().filter(|one| !record.approved.contains(one));
                let new: Vec<_> = new.cloned().collect();
                record.approved.extend(new);
            }
        })?;
        self.tell(Event::Changed);
        Ok(())
    }

    /// Arquivos de fora do Modrinth que o modpack da instância tem.
    pub fn pack_files(&self, instance: &str) -> Vec<String> {
        let mut packs = self.0.packs.lock().unwrap();
        let manifest = packs.of(instance).and_then(|one| one.manifest.as_ref());
        let files = manifest.into_iter().flat_map(|one| &one.files);
        files.map(|file| file.sha1.clone()).collect()
    }

    /// Sai do modpack ou, para quem o criou, o encerra para todos.
    pub fn leave(&self, instance: &str) -> Result<()> {
        let me = self.me().map(|me| me.to_string());
        let closing = self.change_packs(|packs| {
            let record = packs.of(instance)?;
            let (pack, before) = (record.pack.clone(), record.manifest.clone());
            if Some(&record.owner) == me.as_ref()
                && let Some(before) = before
            {
                record.instance = None;
                record.paths.clear();
                return Some(before);
            }
            packs.forget(&pack);
            None
        })?;
        if let Some(before) = closing {
            let pack = before.pack.clone();
            self.sign(Manifest {
                revision: now().max(before.revision + 1),
                code: String::new(),
                files: Vec::new(),
                closed: true,
                ..before
            })?;
            self.spread(pack);
        }
        self.tell(Event::Changed);
        Ok(())
    }

    /// O dono encerrou o modpack, e a instância já foi liberada.
    pub fn ended(&self, instance: &str) -> Result<()> {
        self.change_packs(|packs| {
            if let Some(record) = packs.of(instance) {
                record.instance = None;
            }
        })?;
        self.tell(Event::Changed);
        Ok(())
    }

    /// Troca versões com os participantes de todos os modpacks.
    pub async fn sync_packs(&self) {
        if self.0.packs_endpoint.lock().unwrap().is_none() {
            return;
        }
        let ids: Vec<String> = {
            let mut packs = self.0.packs.lock().unwrap();
            packs.round = packs.round.wrapping_add(1);
            let old = now().saturating_sub(KEEP_CLOSED);
            packs
                .saved
                .records
                .retain(|one| one.instance.is_some() || one.revision() > old);
            packs
                .saved
                .records
                .iter()
                .map(|one| one.pack.clone())
                .collect()
        };
        let before = self.packs();
        join_all(ids.iter().map(|pack| self.sync_pack(pack))).await;
        if self.packs() != before {
            self.tell(Event::Changed);
        }
    }

    /// Sincroniza sem fazer a pessoa esperar por quem está offline.
    fn spread(&self, pack: String) {
        let friends = self.clone();
        tokio::spawn(async move { friends.sync_pack(&pack).await });
    }

    async fn sync_pack(&self, pack: &str) {
        let me = self.me().map(|me| me.to_string());
        let (others, round) = {
            let mut packs = self.0.packs.lock().unwrap();
            let round = packs.round;
            let Some(record) = packs.get(pack) else {
                return;
            };
            let mut all = record.peers.clone();
            all.push(record.owner.clone());
            all.retain(|id| Some(id) != me.as_ref());
            (all, round)
        };
        let (mut online, mut away): (Vec<_>, Vec<_>) = {
            let packs = self.0.packs.lock().unwrap();
            others.into_iter().partition(|id| packs.online(pack, id))
        };
        online.truncate(ASK_ONLINE);
        if !away.is_empty() {
            let start = round * ASK_OTHERS % away.len();
            away.rotate_left(start);
            away.truncate(ASK_OTHERS);
        }
        online.extend(away);
        join_all(online.iter().map(|id| self.compare(pack, id))).await;
    }

    /// Compara a versão com a de outro participante e passa a mais nova.
    async fn compare(&self, pack: &str, id: &str) {
        let Some((revision, peers)) = self.mine(pack) else {
            return;
        };
        let asked = Instant::now();
        let ask = Ask::Pack {
            pack: pack.to_owned(),
            revision,
            peers,
        };
        let Ok((answer, _)) = self.ask(id, &ask).await else {
            let mut packs = self.0.packs.lock().unwrap();
            let key = (pack.to_owned(), id.to_owned());
            if packs.seen.get(&key).is_some_and(|at| *at < asked) {
                packs.seen.remove(&key);
            }
            return;
        };
        let Answer::Pack {
            revision: theirs,
            signed,
            peers,
        } = answer
        else {
            // Ele saiu do modpack.
            let _ = self.change_packs(|packs| {
                packs.seen.remove(&(pack.to_owned(), id.to_owned()));
                if let Some(record) = packs.get(pack) {
                    record.peers.retain(|one| one != id);
                }
            });
            return;
        };
        self.met(pack, id, peers);
        if let Some(signed) = signed {
            self.take_version(pack, signed);
        }
        let newer = {
            let mut packs = self.0.packs.lock().unwrap();
            let record = packs.get(pack).filter(|one| one.revision() > theirs);
            record.and_then(|one| one.signed.clone())
        };
        if let Some(signed) = newer {
            let pack = pack.to_owned();
            let _ = self.ask(id, &Ask::Offer { pack, signed }).await;
        }
    }

    /// A versão deste computador e quem já respondeu nesta sessão.
    fn mine(&self, pack: &str) -> Option<(u64, Vec<String>)> {
        let mut packs = self.0.packs.lock().unwrap();
        let record = packs.get(pack)?;
        let (revision, peers) = (record.revision(), record.peers.clone());
        let online = peers.into_iter().filter(|id| packs.online(pack, id));
        Some((revision, online.collect()))
    }

    fn met(&self, pack: &str, id: &str, peers: Vec<String>) {
        let me = self.me();
        let was_online = {
            let mut packs = self.0.packs.lock().unwrap();
            let was_online = packs.online(pack, id);
            packs
                .seen
                .insert((pack.to_owned(), id.to_owned()), Instant::now());
            let Some(record) = packs.get(pack) else {
                return;
            };
            let before = record.peers.len();
            record.learn([id.to_owned()].into_iter().chain(peers), me);
            if record.peers.len() != before {
                let _ = save(&self.packs_path(), &packs.saved);
            }
            was_online
        };
        if !was_online {
            self.tell(Event::Changed);
        }
    }

    /// Guarda uma versão recebida, se ela for do dono e mais nova.
    fn take_version(&self, pack: &str, signed: Signed) -> bool {
        let me = self.me().map(|me| me.to_string());
        let fresh = self.change_packs(|packs| {
            let record = packs.get(pack)?;
            if Some(&record.owner) == me.as_ref() {
                return None;
            }
            let manifest = signed.open(record.owner.parse().ok()?, pack)?;
            if manifest.revision <= record.revision() {
                return None;
            }
            record.signed = Some(signed);
            record.manifest = Some(manifest);
            Some(())
        });
        let fresh = fresh.is_ok_and(|fresh| fresh.is_some());
        if fresh {
            self.tell(Event::Pack);
        }
        fresh
    }

    /// Recebe um arquivo de qualquer participante online.
    async fn receive_shared(&self, pack: &str, file: &SharedFile, target: &Path) -> Result<()> {
        let me = self.me().map(|me| me.to_string());
        let mut sources = {
            let mut packs = self.0.packs.lock().unwrap();
            let record = packs.get(pack);
            let mut all = record.map_or(Vec::new(), |one| {
                let mut all = one.peers.clone();
                all.push(one.owner.clone());
                all
            });
            all.retain(|id| packs.online(pack, id));
            all
        };
        sources.retain(|id| Some(id) != me.as_ref());
        self.receive_from(&sources, pack, file, target).await
    }

    /// Recebe um arquivo do modpack: de quem está online ou, para um convite,
    /// de quem respondeu a ele.
    pub async fn receive_pack(
        &self,
        invited: Option<&Invited>,
        pack: &str,
        file: &SharedFile,
        target: &Path,
    ) -> Result<()> {
        match invited {
            None => self.receive_shared(pack, file, target).await,
            Some(Invited { record, .. }) => {
                let mut sources = record.peers.clone();
                sources.push(record.owner.clone());
                self.receive_from(&sources, pack, file, target).await
            }
        }
    }

    async fn receive_from(
        &self,
        sources: &[String],
        pack: &str,
        file: &SharedFile,
        target: &Path,
    ) -> Result<()> {
        for id in sources {
            let ask = Ask::PackFile {
                pack: pack.to_owned(),
                sha1: file.sha1.clone(),
            };
            if let Ok((Answer::Ready, stream)) = self.ask(id, &ask).await
                && store(stream, file, target).await.is_ok()
            {
                return Ok(());
            }
        }
        Err(OFFLINE)
    }

    /// Responde a outro participante. Quem não conhece o modpack não descobre
    /// nem se ele existe.
    pub(super) async fn attend_pack(
        &self,
        id: &str,
        ask: Ask,
        send: &mut SendStream,
    ) -> Option<()> {
        match ask {
            Ask::Pack {
                pack,
                revision,
                peers,
            } => {
                let Some((mine, known)) = self.mine(&pack) else {
                    return write(send, &Answer::Refused).await;
                };
                self.met(&pack, id, peers);
                let signed = {
                    let mut packs = self.0.packs.lock().unwrap();
                    let record = packs.get(&pack).filter(|_| mine > revision);
                    record.and_then(|one| one.signed.clone())
                };
                let answer = Answer::Pack {
                    revision: mine,
                    signed,
                    peers: known,
                };
                write(send, &answer).await
            }
            Ask::Offer { pack, signed } => {
                let taken = self.take_version(&pack, signed);
                let answer = if taken {
                    Answer::Ready
                } else {
                    Answer::Refused
                };
                write(send, &answer).await
            }
            Ask::PackFile { pack, sha1 } => {
                let path = {
                    let mut packs = self.0.packs.lock().unwrap();
                    packs.get(&pack).and_then(|record| {
                        let files = &record.manifest.as_ref()?.files;
                        files.iter().find(|file| file.sha1 == sha1)?;
                        record.paths.get(&sha1).cloned()
                    })
                };
                super::send_file(path, send).await
            }
            _ => None,
        }
    }
}

impl Record {
    /// Junta participantes, sem repetir nem incluir o dono e este computador.
    fn learn(&mut self, ids: impl IntoIterator<Item = String>, me: Option<EndpointId>) {
        for id in ids {
            let Ok(key) = id.parse::<EndpointId>() else {
                continue;
            };
            let id = key.to_string();
            if self.peers.len() < MAX_PEERS
                && Some(key) != me
                && id != self.owner
                && !self.peers.contains(&id)
            {
                self.peers.push(id);
            }
        }
    }
}

impl Packs {
    pub fn new(saved: SavedPacks) -> Self {
        Self {
            saved,
            ..Self::default()
        }
    }

    fn get(&mut self, pack: &str) -> Option<&mut Record> {
        self.saved.records.iter_mut().find(|one| one.pack == pack)
    }

    fn of(&mut self, instance: &str) -> Option<&mut Record> {
        self.saved
            .records
            .iter_mut()
            .find(|one| one.instance.as_deref() == Some(instance))
    }

    fn forget(&mut self, pack: &str) {
        self.saved.records.retain(|one| one.pack != pack);
        self.seen.retain(|(one, _), _| one != pack);
    }

    fn online(&self, pack: &str, id: &str) -> bool {
        let key = (pack.to_owned(), id.to_owned());
        self.seen.get(&key).is_some_and(|at| at.elapsed() < FRESH)
    }
}

/// Resumo curto de um texto, para comparar conteúdos.
pub(crate) fn digest(text: &str) -> String {
    hex(&Sha1::digest(text))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use iroh::address_lookup::memory::MemoryLookup;

    use super::{
        super::{secret, tests::Person},
        *,
    };

    fn invite(person: &Person) -> String {
        person.friends.view().packs[0].invite.clone()
    }

    async fn follow(person: &Person, code: &str) {
        let invited = person.friends.open_invite(code).await.unwrap();
        let approved = Vec::new();
        let done = person
            .friends
            .follow(invited, "minha", approved, HashMap::new());
        done.unwrap();
        person.friends.sync_packs().await;
    }

    async fn publish(person: &Person, code: &str, files: Vec<(SharedFile, PathBuf)>) -> bool {
        let friends = &person.friends;
        let done = friends.publish("vila", String::new(), code.into(), files, Vec::new());
        done.await.unwrap()
    }

    fn due(person: &Person) -> Vec<String> {
        let due = person.friends.due().into_iter();
        due.map(|due| due.manifest.code).collect()
    }

    /// Sem sockets próprios, não há IP a mostrar nem conexão direta possível.
    #[tokio::test(flavor = "multi_thread")]
    async fn packs_never_expose_the_address() {
        let endpoint = super::super::hidden_network().bind().await.unwrap();
        assert!(endpoint.bound_sockets().is_empty());
        assert_eq!(endpoint.addr().ip_addrs().count(), 0);
        endpoint.close().await;
    }

    #[tokio::test]
    async fn changes_reach_everyone_even_without_the_owner() {
        let lookup = MemoryLookup::new();
        let mut ana = Person::new("Ana", &lookup).await;
        let mut leo = Person::new("Leo", &lookup).await;
        let ze = Person::new("Zé", &lookup).await;
        ana.friends.share("vila").await.unwrap();
        ana.friends.share("vila").await.unwrap();
        assert_eq!(ana.friends.view().packs.len(), 1);
        assert!(publish(&ana, "a", Vec::new()).await);
        assert!(!publish(&ana, "a", Vec::new()).await);

        assert!(ana.friends.open_invite(&invite(&ana)).await.is_err());
        follow(&leo, &invite(&ana)).await;
        assert!(due(&leo).is_empty());
        assert_eq!(ana.friends.view().packs[0].online, 1);
        // Um modpack não torna ninguém amigo.
        assert!(ana.bonds().is_empty() && leo.bonds().is_empty());
        let ana_id = ana.friends.me().unwrap().to_string();
        let friend = secret(&ana.friends.saved()).unwrap().public().to_string();
        assert_ne!(ana_id, friend);

        // A mudança chega sem o Leo perguntar.
        ana.events();
        assert!(publish(&ana, "b", Vec::new()).await);
        assert_eq!(leo.events(), [Event::Pack]);
        assert_eq!(due(&leo), ["b"]);
        let version = leo.friends.due().remove(0);
        leo.friends.applied(&version, HashMap::new()).unwrap();
        assert!(due(&leo).is_empty());

        // Com a Ana offline, o convite do Leo funciona.
        let (from_ana, from_leo) = (invite(&ana), invite(&leo));
        assert_ne!(from_ana, from_leo);
        ana.leave_network().await;
        assert!(ze.friends.open_invite(&from_ana).await.is_err());
        follow(&ze, &from_leo).await;
        assert!(due(&ze).is_empty());

        // O Zé estava fora quando a Ana publicou, e recebe do Leo.
        ze.leave_network().await;
        ana.restart(&lookup).await;
        assert!(publish(&ana, "c", Vec::new()).await);
        assert_eq!(due(&leo), ["c"]);
        ana.leave_network().await;
        ze.restart(&lookup).await;
        assert!(due(&ze).is_empty());
        ze.friends.sync_packs().await;
        assert_eq!(due(&ze), ["c"]);

        // Encerrar também chega a todos.
        ana.restart(&lookup).await;
        ana.friends.leave("vila").unwrap();
        ana.friends.sync_packs().await;
        assert!(ana.friends.view().packs.is_empty());
        ze.friends.sync_packs().await;
        for person in [&leo, &ze] {
            assert!(person.friends.due()[0].manifest.closed);
            person.friends.ended("minha").unwrap();
            assert!(person.friends.view().packs.is_empty());
        }
        assert!(ze.friends.open_invite(&from_leo).await.is_err());
    }

    #[tokio::test]
    async fn only_the_owner_changes_the_modpack() {
        let lookup = MemoryLookup::new();
        let ana = Person::new("Ana", &lookup).await;
        let leo = Person::new("Leo", &lookup).await;
        let ze = Person::new("Zé", &lookup).await;
        ana.friends.share("vila").await.unwrap();
        publish(&ana, "a", Vec::new()).await;
        follow(&leo, &invite(&ana)).await;
        let leo_id = leo.friends.me().unwrap().to_string();

        let (pack, first) = {
            let packs = ana.friends.0.packs.lock().unwrap();
            let record = &packs.saved.records[0];
            (record.pack.clone(), record.signed.clone().unwrap())
        };
        publish(&ana, "b", Vec::new()).await;
        let current = leo.friends.due().remove(0).manifest;
        let forged = Manifest {
            revision: current.revision + 100,
            code: "malicioso".into(),
            ..current.clone()
        };
        let body = serde_json::to_string(&forged).unwrap();
        let key = ze.friends.packs_key().unwrap();
        let signature = hex(&key.sign(format!("{PURPOSE}{body}").as_bytes()).to_bytes());
        // Assinada por outra pessoa, com a assinatura de outra versão e antiga.
        for signed in [
            Signed {
                body: body.clone(),
                signature,
            },
            Signed {
                body,
                signature: first.signature.clone(),
            },
            first,
        ] {
            let offer = Ask::Offer {
                pack: pack.clone(),
                signed,
            };
            let answer = ze.friends.ask(&leo_id, &offer).await.unwrap().0;
            assert!(matches!(answer, Answer::Refused));
        }
        assert_eq!(leo.friends.due()[0].manifest, current);

        // Sem o convite, não dá para saber de nada.
        let ask = Ask::Pack {
            pack: "0".repeat(32),
            revision: 0,
            peers: Vec::new(),
        };
        let answer = ze.friends.ask(&leo_id, &ask).await.unwrap().0;
        assert!(matches!(answer, Answer::Refused));
    }

    #[tokio::test]
    async fn direct_files_need_approval() {
        let lookup = MemoryLookup::new();
        let ana = Person::new("Ana", &lookup).await;
        let leo = Person::new("Leo", &lookup).await;
        ana.friends.share("vila").await.unwrap();
        publish(&ana, "a", Vec::new()).await;
        follow(&leo, &invite(&ana)).await;

        let path = ana.dir.path().join("meu.jar");
        fs::write(&path, "conteúdo").unwrap();
        let file = SharedFile {
            name: "meu.jar".into(),
            sha1: digest("conteúdo"),
            size: "conteúdo".len() as u64,
        };
        publish(&ana, "a", vec![(file.clone(), path)]).await;
        let view = || leo.friends.view().packs.remove(0);
        assert_eq!(view().waiting, std::slice::from_ref(&file));
        let version = leo.friends.due().remove(0);
        assert!(version.approved.is_empty());
        leo.friends.applied(&version, HashMap::new()).unwrap();
        assert!(leo.friends.due().is_empty());

        let approved = std::slice::from_ref(&file.sha1);
        leo.friends.approve("minha", approved).unwrap();
        assert_eq!((view().waiting.len(), view().missing), (0, 1));
        let version = leo.friends.due().remove(0);
        let target = leo.dir.path().join("store/meu");
        let pack = &version.manifest.pack;
        let received = leo.friends.receive_pack(None, pack, &file, &target).await;
        received.unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "conteúdo");
        let paths = [(file.sha1.clone(), target)].into();
        leo.friends.applied(&version, paths).unwrap();
        assert!(leo.friends.due().is_empty() && view().missing == 0);
    }

    #[test]
    fn refuses_damaged_invites() {
        let key = |n: u8| iroh::SecretKey::from_bytes(&[n; 32]).public();
        let code = invite_of(key(1), &"ab".repeat(16), key(2)).unwrap();
        assert!(is_invite(&code) && !is_invite("tri1abc"));
        let read = read_invite(&format!(" {code}\n")).unwrap();
        assert_eq!((read.owner, read.via), (key(1), Some(key(2))));
        assert_eq!(read.pack, "ab".repeat(16));
        let short = invite_of(key(1), &"ab".repeat(16), key(1)).unwrap();
        assert!(read_invite(&short).unwrap().via.is_none());
        assert!(short.len() < 80, "{}", short.len());
        for wrong in ["tris1", &code[..code.len() - 2], "tri1abc"] {
            assert!(read_invite(wrong).is_err(), "{wrong}");
        }
    }
}
