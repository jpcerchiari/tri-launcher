//! Troca de instâncias por um código de uma linha, sem servidor.
//!
//! O código só aponta para o Modrinth: diz o jogo, o loader e a versão exata
//! de cada item, ou o modpack e o que foi posto além dele.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use base64::{
    Engine,
    alphabet::Alphabet,
    engine::{GeneralPurpose, general_purpose::NO_PAD},
};
use serde::Serialize;
use sha1::{Digest, Sha1};

use super::{
    Content, Item, Pack, Report, State, item, read_overrides,
    share::{CONTENT, LocalFile, scan},
};
use crate::{
    Error, Result,
    config::GameConfig,
    download::Check,
    install::blocking,
    instances::Instance,
    loaders::{Kind, Loader},
    modrinth::{Details, ProjectType, ProjectVersion, Target},
};

/// Começo de todo código. O número muda se o formato mudar.
const PREFIX: &str = "tri1";
pub const MAX_CODE: usize = 64 * 1024;
const MAX_NAME: usize = 80;
/// Identificadores do Modrinth: 8 caracteres, que cabem em 6 bytes.
const ID_CHARS: usize = 8;
const ID_BYTES: usize = 6;
const CHECK_BYTES: usize = 3;
const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
/// Na ordem em que as listas aparecem no código.
const KINDS: [ProjectType; 3] = [
    ProjectType::Mod,
    ProjectType::ResourcePack,
    ProjectType::Shader,
];
/// Na ordem dos números gravados, a partir do 1.
const LOADERS: [Kind; 4] = [Kind::Fabric, Kind::Quilt, Kind::NeoForge, Kind::Forge];
const WITH_PACK: u8 = 0b1000;

const INVALID: Error = Error::ShareCode("código inválido; copie-o novamente por inteiro");

/// O que o código carrega.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Recipe {
    /// Vazio quando é o nome do próprio modpack.
    name: String,
    base: Base,
    items: Vec<(ProjectType, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Base {
    /// Versão do modpack, que já define o jogo e o loader.
    Pack(String),
    Game {
        minecraft: String,
        loader: Option<Loader>,
    },
}

/// Um código pronto para enviar.
#[derive(Debug, Clone, Serialize)]
pub struct Code {
    pub code: String,
    pub pack: Option<String>,
    /// Itens no código, sem contar os do modpack.
    pub items: usize,
    /// Arquivos que não estão no Modrinth.
    pub left_out: Vec<String>,
}

/// O que será instalado, para a pessoa conferir antes.
#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    pub name: String,
    pub minecraft: String,
    pub loader: Option<Kind>,
    pub pack: Option<PreviewItem>,
    /// Escolhidos por quem enviou.
    pub items: Vec<PreviewItem>,
    /// Itens que saíram do Modrinth depois que o código foi feito.
    pub missing: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreviewItem {
    pub kind: ProjectType,
    pub title: String,
    pub icon_url: Option<String>,
    pub version_number: String,
}

/// O código com as informações do Modrinth.
struct Loaded {
    recipe: Recipe,
    pack: Option<(ProjectVersion, String, Option<String>)>,
    items: Vec<(ProjectType, ProjectVersion)>,
    projects: HashMap<String, Details>,
}

/// O conteúdo de um código, já baixado.
pub(super) struct Ready {
    pub name: String,
    pub target: Target,
    pub state: State,
    /// Modpack de onde tirar os arquivos soltos.
    pub archive: Option<PathBuf>,
}

impl Content {
    /// Descreve a instância em uma linha.
    pub async fn share_code(&self, id: &str) -> Result<Code> {
        let (code, left_out) = self.describe(id).await?;
        let name = |file: LocalFile| file.path.rsplit('/').next().unwrap_or_default().to_owned();
        Ok(Code {
            left_out: left_out.into_iter().map(name).collect(),
            ..code
        })
    }

    /// O código da instância e os arquivos que não couberam nele.
    pub(super) async fn describe(&self, id: &str) -> Result<(Code, Vec<LocalFile>)> {
        let instance = self.instances.get(id)?;
        let state = self.state(id)?;
        let dir = self.instances.game_dir(id)?;
        let files = blocking(move || scan(&dir, &CONTENT)).await?;
        let mut from_pack: HashSet<(String, String)> = state
            .items
            .into_iter()
            // Sem o modpack, quem importa não teria de onde tirá-los.
            // Os de um modpack compartilhado têm projeto e vão no código.
            .filter(|item| item.from_pack && item.project.is_none() && state.pack.is_some())
            .map(|item| (item.path, item.sha1))
            .collect();
        if let Some(pack) = &state.pack {
            from_pack.extend(self.loose_files(pack).await?);
        }
        let files: Vec<_> = files
            .into_iter()
            .filter(|file| !from_pack.contains(&(file.path.clone(), file.sha1.clone())))
            .collect();
        let hashes: Vec<String> = files.iter().map(|file| file.sha1.clone()).collect();
        let known = self.api.versions_of(&hashes).await?;

        let (mut items, mut left_out) = (Vec::new(), Vec::new());
        for file in files {
            // Quem importa baixa o arquivo principal da versão.
            let version = known.get(&file.sha1).filter(|version| {
                let main = version.file();
                pack_id(&version.id).is_some()
                    && main.is_ok_and(|main| main.hashes.sha1 == file.sha1)
            });
            match version {
                Some(version) => items.push((kind_of(&file.path), version.id.clone())),
                None => left_out.push(file),
            }
        }
        let same_name = |pack: &Pack| pack.title == instance.name;
        let recipe = Recipe {
            name: match &state.pack {
                Some(pack) if same_name(pack) => String::new(),
                _ => instance.name,
            },
            base: match &state.pack {
                Some(pack) => Base::Pack(pack.version.clone()),
                None => Base::Game {
                    minecraft: instance.version,
                    loader: instance.loader,
                },
            },
            items,
        };
        let code = Code {
            code: encode(&recipe)?,
            pack: state.pack.map(|pack| pack.title),
            items: recipe.items.len(),
            left_out: Vec::new(),
        };
        Ok((code, left_out))
    }

    /// Conteúdo que o modpack traz dentro do próprio arquivo.
    pub(super) async fn loose_files(&self, pack: &Pack) -> Result<Vec<(String, String)>> {
        let job = self.job(&self.api.version(&pack.version).await?)?;
        let archive = job.path.clone();
        self.downloader.all(&[job], Check::Size, &|_| {}).await?;
        blocking(move || {
            Ok(read_overrides(&archive, true)?
                .into_iter()
                .filter(|(path, _)| {
                    let folder = path.split('/').next().unwrap_or_default();
                    CONTENT.contains(&folder)
                })
                .map(|(path, bytes)| {
                    let digest = Sha1::digest(&bytes);
                    (path, digest.iter().map(|b| format!("{b:02x}")).collect())
                })
                .collect())
        })
        .await
    }

    /// Lê um código e mostra o que ele instala.
    pub async fn read_code(&self, code: &str) -> Result<Preview> {
        let loaded = self.load_code(code).await?;
        let shown = |kind: ProjectType, version: &ProjectVersion| {
            let project = loaded.projects.get(&version.project_id);
            PreviewItem {
                kind,
                title: project
                    .map_or(&version.version_number, |p| &p.title)
                    .clone(),
                icon_url: project.and_then(|project| project.icon_url.clone()),
                version_number: version.version_number.clone(),
            }
        };
        let (minecraft, loader) = match (&loaded.recipe.base, &loaded.pack) {
            (Base::Game { minecraft, loader }, _) => {
                (minecraft.clone(), loader.as_ref().map(|loader| loader.kind))
            }
            (_, Some((version, ..))) => (
                version.game_versions.last().cloned().unwrap_or_default(),
                LOADERS
                    .into_iter()
                    .find(|kind| version.loaders.iter().any(|name| name == kind.as_str())),
            ),
            (_, None) => return Err(INVALID),
        };
        Ok(Preview {
            name: loaded.name(),
            minecraft,
            loader,
            missing: loaded.recipe.items.len() - loaded.items.len(),
            items: loaded
                .items
                .iter()
                .map(|(kind, version)| shown(*kind, version))
                .collect(),
            pack: loaded.pack.map(|(version, title, icon_url)| PreviewItem {
                kind: ProjectType::Modpack,
                title,
                icon_url,
                version_number: version.version_number,
            }),
        })
    }

    /// Cria uma instância com o que o código descreve.
    pub async fn import_code(
        &self,
        code: &str,
        config: &GameConfig,
        report: Report<'_>,
    ) -> Result<Instance> {
        let ready = self.assemble(code, report).await?;
        let instance = self.instances.create(
            &ready.name,
            &ready.target.minecraft,
            ready.target.loader,
            config,
        )?;
        self.fill(&instance, ready.state, ready.archive).await?;
        self.instances.get(&instance.id)
    }

    /// Baixa tudo o que o código descreve, sem mexer em nenhuma instância.
    pub(super) async fn assemble(&self, code: &str, report: Report<'_>) -> Result<Ready> {
        let loaded = self.load_code(code).await?;
        let name = loaded.name();
        let mut state = State::default();
        let mut jobs = Vec::new();
        for (kind, version) in &loaded.items {
            let title = loaded
                .projects
                .get(&version.project_id)
                .map_or(&version.version_number, |project| &project.title);
            jobs.push(self.job(version)?);
            state.items.push(item(*kind, title.clone(), version)?);
        }
        let mut archive = None;
        let (minecraft, loader) = match (loaded.recipe.base, loaded.pack) {
            (Base::Game { minecraft, loader }, _) => (minecraft, loader),
            (_, Some((version, title, _))) => {
                let pack = self.load_pack(version, title, report).await?;
                archive = Some(pack.archive);
                state.pack = Some(pack.pack);
                let taken: HashSet<String> =
                    pack.items.iter().map(|item| item.path.clone()).collect();
                state.items.retain(|item| !taken.contains(&item.path));
                state.items.extend(pack.items);
                (pack.target.minecraft, pack.target.loader)
            }
            (_, None) => return Err(INVALID),
        };
        self.downloader.all(&jobs, Check::Size, report).await?;
        let mut seen: HashSet<String> = HashSet::new();
        state
            .items
            .retain(|one: &Item| seen.insert(one.path.clone()));
        Ok(Ready {
            name,
            target: Target { minecraft, loader },
            state,
            archive,
        })
    }

    async fn load_code(&self, code: &str) -> Result<Loaded> {
        let recipe = decode(code)?;
        let mut wanted: Vec<&str> = recipe.items.iter().map(|(_, id)| id.as_str()).collect();
        if let Base::Pack(id) = &recipe.base {
            wanted.push(id);
        }
        let mut versions = self.api.versions_by_id(&wanted).await?;
        let pack = match &recipe.base {
            Base::Game { .. } => None,
            Base::Pack(id) => Some(versions.remove(id).ok_or(Error::ShareCode(
                "o modpack deste código não está mais disponível no Modrinth",
            ))?),
        };
        let items: Vec<_> = recipe
            .items
            .iter()
            .filter_map(|(kind, id)| Some((*kind, versions.remove(id)?)))
            .collect();
        let ids: HashSet<&str> = items
            .iter()
            .map(|(_, version)| version)
            .chain(&pack)
            .map(|version| version.project_id.as_str())
            .collect();
        let projects = self
            .api
            .projects(&ids.into_iter().collect::<Vec<_>>())
            .await?;
        let pack = pack.map(|version| {
            let project = projects.get(&version.project_id);
            let title = project
                .map_or("Modpack", |project| &project.title)
                .to_owned();
            let icon = project.and_then(|project| project.icon_url.clone());
            (version, title, icon)
        });
        Ok(Loaded {
            recipe,
            pack,
            items,
            projects,
        })
    }
}

impl Loaded {
    fn name(&self) -> String {
        match (self.recipe.name.trim(), &self.pack, &self.recipe.base) {
            ("", Some((_, title, _)), _) => title.clone(),
            ("", None, Base::Game { minecraft, .. }) => minecraft.clone(),
            (name, ..) => name.to_owned(),
        }
    }
}

fn kind_of(path: &str) -> ProjectType {
    KINDS
        .into_iter()
        .find(|kind| path.split('/').next() == Some(kind.folder()))
        .unwrap_or(ProjectType::Mod)
}

/// Sem `_`, que os aplicativos de mensagem tomam por formatação.
fn text_engine() -> GeneralPurpose {
    let alphabet =
        Alphabet::new("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+-")
            .expect("o alfabeto é válido");
    GeneralPurpose::new(&alphabet, NO_PAD)
}

fn pack_id(id: &str) -> Option<[u8; ID_BYTES]> {
    if id.len() != ID_CHARS {
        return None;
    }
    let mut number = 0u64;
    for byte in id.bytes() {
        let digit = DIGITS.iter().position(|one| *one == byte)?;
        number = number * 62 + digit as u64;
    }
    let bytes = number.to_be_bytes();
    bytes[8 - ID_BYTES..].try_into().ok()
}

fn unpack_id(bytes: &[u8]) -> Option<String> {
    let mut number = bytes
        .iter()
        .fold(0, |sum, byte| sum << 8 | u64::from(*byte));
    let mut id = [0; ID_CHARS];
    for digit in id.iter_mut().rev() {
        *digit = DIGITS[(number % 62) as usize];
        number /= 62;
    }
    (number == 0).then(|| String::from_utf8_lossy(&id).into_owned())
}

fn put_text(out: &mut Vec<u8>, text: &str) -> Result<()> {
    out.push(u8::try_from(text.len()).map_err(|_| INVALID)?);
    out.extend(text.as_bytes());
    Ok(())
}

fn check_of(bytes: &[u8]) -> [u8; CHECK_BYTES] {
    let digest = Sha1::digest(bytes);
    std::array::from_fn(|index| digest[index])
}

/// Transforma os bytes em um texto de uma linha que denuncia cópias incompletas.
pub(crate) fn sealed(prefix: &str, mut bytes: Vec<u8>) -> String {
    let check = check_of(&bytes);
    bytes.extend(check);
    format!("{prefix}{}", text_engine().encode(bytes))
}

pub(crate) fn unsealed(prefix: &str, code: &str) -> Option<Vec<u8>> {
    if code.len() > MAX_CODE {
        return None;
    }
    // Quem envia pode ter quebrado a linha.
    let code: String = code.split_whitespace().collect();
    let mut bytes = text_engine().decode(code.strip_prefix(prefix)?).ok()?;
    let check = bytes.split_off(bytes.len().checked_sub(CHECK_BYTES)?);
    (check == check_of(&bytes)).then_some(bytes)
}

/// Um byte com o loader e se há modpack, a base, o nome, as três listas e a
/// verificação. A lista de mods vai até o fim e não precisa de tamanho.
fn encode(recipe: &Recipe) -> Result<String> {
    let mut out = Vec::new();
    match &recipe.base {
        Base::Pack(id) => {
            out.push(WITH_PACK);
            out.extend(pack_id(id).ok_or(INVALID)?);
        }
        Base::Game { minecraft, loader } => {
            let number = |loader: &Loader| LOADERS.iter().position(|kind| *kind == loader.kind);
            out.push(loader.as_ref().and_then(number).map_or(0, |n| n as u8 + 1));
            put_text(&mut out, minecraft)?;
            if let Some(loader) = loader {
                put_text(&mut out, &loader.version)?;
            }
        }
    }
    // O tamanho vai em um byte; nomes longos são cortados.
    let mut end = recipe.name.len().min(usize::from(u8::MAX));
    while !recipe.name.is_char_boundary(end) {
        end -= 1;
    }
    put_text(&mut out, &recipe.name[..end])?;
    let of = |kind| recipe.items.iter().filter(move |(one, _)| *one == kind);
    for kind in &KINDS[1..] {
        out.push(u8::try_from(of(*kind).count()).map_err(|_| {
            Error::ShareCode(
                "há resource packs ou shaders demais para um código; exporte um arquivo",
            )
        })?);
    }
    for kind in [KINDS[1], KINDS[2], KINDS[0]] {
        for (_, id) in of(kind) {
            out.extend(pack_id(id).ok_or(INVALID)?);
        }
    }
    Ok(sealed(PREFIX, out))
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count).ok_or(INVALID)?;
        self.0 = rest;
        Ok(taken)
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn text(&mut self) -> Result<String> {
        let size = self.byte()?;
        let bytes = self.take(size.into())?.to_vec();
        String::from_utf8(bytes).map_err(|_| INVALID)
    }

    /// Versão do jogo ou do loader, que entra em endereços e caminhos.
    fn version(&mut self) -> Result<String> {
        let text = self.text()?;
        let safe = |c: char| c.is_ascii_alphanumeric() || " ._+-".contains(c);
        if text.is_empty() || text.contains("..") || !text.chars().all(safe) {
            return Err(INVALID);
        }
        Ok(text)
    }

    fn id(&mut self) -> Result<String> {
        unpack_id(self.take(ID_BYTES)?).ok_or(INVALID)
    }
}

fn decode(code: &str) -> Result<Recipe> {
    let Some(bytes) = unsealed(PREFIX, code) else {
        let version = code.trim_start().strip_prefix("tri").unwrap_or_default();
        let newer = version.starts_with(|c: char| c.is_ascii_digit() && c != '1');
        return Err(if newer {
            Error::ShareCode("este código requer uma versão mais nova do launcher")
        } else {
            INVALID
        });
    };
    let mut data = Reader(&bytes);
    let base = match data.byte()? {
        WITH_PACK => Base::Pack(data.id()?),
        number => {
            let minecraft = data.version()?;
            let loader = match number {
                0 => None,
                _ => Some(Loader {
                    kind: *LOADERS.get(usize::from(number) - 1).ok_or(INVALID)?,
                    version: data.version()?,
                }),
            };
            Base::Game { minecraft, loader }
        }
    };
    let name = data.text()?;
    let name = name.chars().filter(|c| !c.is_control()).take(MAX_NAME);
    let name = name.collect();
    let counts = [data.byte()?, data.byte()?];
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    let mut add = |kind, id: String| {
        if seen.insert(id.clone()) {
            items.push((kind, id));
        }
    };
    for (kind, count) in KINDS[1..].iter().zip(counts) {
        for _ in 0..count {
            add(*kind, data.id()?);
        }
    }
    while !data.0.is_empty() {
        add(KINDS[0], data.id()?);
    }
    Ok(Recipe { name, base, items })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(mods: usize) -> Recipe {
        Recipe {
            name: "Sobrevivência".into(),
            base: Base::Game {
                minecraft: "1.21.1".into(),
                loader: Some(Loader {
                    kind: Kind::NeoForge,
                    version: "21.1.200".into(),
                }),
            },
            items: [
                (ProjectType::ResourcePack, "00000000".to_owned()),
                (ProjectType::Shader, "zzzzzzzz".to_owned()),
            ]
            .into_iter()
            .chain((0..mods).map(|n| (ProjectType::Mod, format!("P7dR{n:04}"))))
            .collect(),
        }
    }

    #[test]
    fn reads_back_what_it_writes() {
        let full = recipe(30);
        let code = encode(&full).unwrap();
        assert!(code.len() < 330, "{}", code.len());
        assert!(!code.contains(['_', ' ', '/', '=']));
        assert_eq!(decode(&code).unwrap(), full);
        // Uma quebra de linha no meio não atrapalha.
        let broken = format!(" {}\n{} ", &code[..40], &code[40..]);
        assert_eq!(decode(&broken).unwrap(), full);

        let pack = Recipe {
            name: String::new(),
            base: Base::Pack("AbCd1234".into()),
            items: Vec::new(),
        };
        let code = encode(&pack).unwrap();
        assert!(code.len() <= 25, "{}", code.len());
        assert_eq!(decode(&code).unwrap(), pack);
    }

    #[test]
    fn refuses_damaged_codes() {
        let code = encode(&recipe(3)).unwrap();
        for wrong in [
            "",
            "tri",
            "tri1",
            "é",
            "01a128ee-eea7-1c65-f7b9-b6739559605b",
            &code[..code.len() - 1],
            &code[..code.len() - 8],
            &code.replacen("P", "Q", 1).replacen("A", "B", 1),
        ] {
            assert!(matches!(decode(wrong), Err(Error::ShareCode(_))), "{wrong}");
        }
        let newer = decode(&code.replacen("tri1", "tri2", 1)).unwrap_err();
        assert!(newer.to_string().contains("mais nova"));
    }

    #[test]
    fn refuses_versions_that_leave_the_folder() {
        for minecraft in ["../../fora", "a/b", "..", ""] {
            let base = Base::Game {
                minecraft: minecraft.into(),
                loader: None,
            };
            let code = encode(&Recipe { base, ..recipe(0) }).unwrap();
            assert!(decode(&code).is_err(), "{minecraft}");
        }
    }

    #[test]
    fn cuts_long_names_between_letters() {
        let long = Recipe {
            name: "ã".repeat(200),
            ..recipe(0)
        };
        let read = decode(&encode(&long).unwrap()).unwrap();
        assert_eq!(read.name, "ã".repeat(MAX_NAME));
    }
}
