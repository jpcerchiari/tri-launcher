//! Bedrock para Windows, aberto por um motor trocável, e importação de
//! pacotes e mundos.
//!
//! O launcher não mexe na licença: quem confere a conta é o próprio jogo.

use std::{
    fs,
    io::{Cursor, Read, Seek, Write},
    path::{Path, PathBuf},
    process::Stdio,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tokio::process::{Child, Command};

use crate::{
    Error, Result,
    bedrock_engine::{Managed, Step},
    error::IoContext,
    launch::in_path,
    outside,
};

/// Limite do conteúdo descompactado, contra arquivos feitos para encher o disco.
const MAX_BYTES: u64 = 8 << 30;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    /// O BedrockOnLinux, instalado e atualizado pelo launcher.
    #[default]
    Managed,
    /// `umu-run` com o Proton escolhido e um jogo já instalado.
    Umu,
    /// Outro launcher de Bedrock, aberto por um comando.
    Command,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bedrock {
    pub engine: Engine,
    /// `Minecraft.Windows.exe` de um jogo já instalado.
    pub exe: String,
    /// Pasta do Proton; vazia, o umu escolhe.
    pub proton: String,
    pub command: String,
    /// Prefixo do Wine, onde ficam mundos e pacotes.
    pub prefix: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Imported {
    pub name: String,
    pub kind: PackKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PackKind {
    Resource,
    Behavior,
    Skin,
    World,
}

impl PackKind {
    fn folder(self) -> &'static str {
        match self {
            Self::Resource => "resource_packs",
            Self::Behavior => "behavior_packs",
            Self::Skin => "skin_packs",
            Self::World => "minecraftWorlds",
        }
    }
}

impl Bedrock {
    /// O que falta para abrir o jogo, se faltar algo.
    pub fn missing(&self, managed: &Managed) -> Option<&'static str> {
        match self.engine {
            Engine::Managed if !managed.installed() => {
                Some("Requer uma conta Microsoft que possua o jogo.")
            }
            Engine::Umu if self.exe.trim().is_empty() => {
                Some("Selecione o arquivo Minecraft.Windows.exe.")
            }
            Engine::Umu if self.prefix.trim().is_empty() => Some("Selecione a pasta do prefixo."),
            Engine::Umu if !in_path("umu-run") => Some("Requer o pacote umu-launcher."),
            Engine::Command if self.command.trim().is_empty() => {
                Some("Informe o comando de execução do Bedrock.")
            }
            _ => None,
        }
    }

    pub fn launch(&self, managed: &Managed) -> Result<Child> {
        if let Some(missing) = self.missing(managed) {
            return Err(Error::BedrockSetup(missing));
        }
        let mut command = match self.engine {
            Engine::Managed => return managed.run(Step::Play),
            Engine::Umu => {
                let exe = Path::new(&self.exe);
                let mut command = Command::from(outside::command("umu-run"));
                command
                    .arg(exe)
                    .env("WINEPREFIX", &self.prefix)
                    .env("GAMEID", "umu-default");
                if !self.proton.trim().is_empty() {
                    command.env("PROTONPATH", &self.proton);
                }
                if let Some(dir) = exe.parent() {
                    fs::metadata(exe).at(exe)?;
                    command.current_dir(dir);
                }
                command
            }
            Engine::Command => {
                let mut command = Command::from(outside::command("sh"));
                command.args(["-c", &self.command]);
                command
            }
        };
        command
            // Um grupo próprio permite fechar também os processos do Wine.
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .at(Path::new("umu-run"))
    }

    /// Pastas `Users/*` do jogo dentro do prefixo.
    fn users(&self) -> Result<Vec<PathBuf>> {
        let prefix = Path::new(self.prefix.trim());
        if self.prefix.trim().is_empty() {
            return Err(Error::BedrockSetup("Selecione a pasta do prefixo."));
        }
        let mut found = Vec::new();
        for drive in ["drive_c", "pfx/drive_c"] {
            for windows_user in subfolders(&prefix.join(drive).join("users")) {
                let users = windows_user.join("AppData/Roaming/Minecraft Bedrock/Users");
                found.extend(subfolders(&users));
            }
            // No umu, `pfx` aponta para o próprio prefixo.
            if !found.is_empty() {
                return Ok(found);
            }
        }
        Err(Error::BedrockSetup(
            "Pasta do jogo não encontrada. Inicie o Bedrock uma vez antes de importar.",
        ))
    }

    /// Pacotes ficam na pasta comum; mundos, na da conta usada por último.
    fn folder(&self, kind: PackKind) -> Result<PathBuf> {
        let is_shared = |path: &PathBuf| {
            path.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("shared"))
        };
        let users = self.users()?;
        let user = if kind == PackKind::World {
            users
                .into_iter()
                .filter(|path| !is_shared(path))
                .max_by_key(|path| {
                    let worlds = path.join("games/com.mojang/minecraftWorlds");
                    fs::metadata(worlds)
                        .or_else(|_| fs::metadata(path))
                        .and_then(|data| data.modified())
                        .ok()
                })
        } else {
            users.into_iter().find(is_shared)
        };
        let user = user.ok_or(Error::BedrockSetup(
            "Inicie o Bedrock e entre na sua conta antes de importar.",
        ))?;
        Ok(user.join("games/com.mojang").join(kind.folder()))
    }

    /// Importa um `.mcpack`, `.mcaddon` ou `.mcworld`.
    pub fn import(&self, file: &Path) -> Result<Vec<Imported>> {
        let title = file.file_stem().unwrap_or_default().to_string_lossy();
        let mut budget = MAX_BYTES;
        let mut done = Vec::new();
        self.import_from(
            fs::File::open(file).at(file)?,
            file,
            &title,
            0,
            &mut budget,
            &mut done,
        )?;
        if done.is_empty() {
            return Err(Error::NotBedrockContent);
        }
        Ok(done)
    }

    fn import_from(
        &self,
        source: impl Read + Seek,
        file: &Path,
        title: &str,
        depth: u8,
        budget: &mut u64,
        done: &mut Vec<Imported>,
    ) -> Result<()> {
        let zip_error = |source| Error::Zip {
            path: file.to_owned(),
            source,
        };
        let mut zip = zip::ZipArchive::new(source).map_err(zip_error)?;
        let mut names = Vec::new();
        for index in 0..zip.len() {
            let entry = zip.by_index(index).map_err(zip_error)?;
            if entry.is_dir() || entry.is_symlink() {
                continue;
            }
            if let Some(name) = entry.enclosed_name() {
                names.push((index, name));
            }
        }

        // Mundos podem trazer pacotes dentro, então são conferidos primeiro.
        for (root, _) in roots(&names, "level.dat") {
            let target = unique(&self.folder(PackKind::World)?, title);
            extract(&mut zip, file, &names, &root, &target, budget)?;
            done.push(Imported {
                name: title.to_owned(),
                kind: PackKind::World,
            });
        }
        if !done.is_empty() && depth == 0 {
            return Ok(());
        }

        for (root, index) in roots(&names, "manifest.json") {
            let mut text = String::new();
            zip.by_index(index)
                .map_err(zip_error)?
                .take(1 << 20)
                .read_to_string(&mut text)
                .at(file)?;
            let manifest: Manifest =
                serde_json::from_str(&strip_comments(&text)).map_err(|source| Error::Json {
                    origin: "manifest.json".to_owned(),
                    source,
                })?;
            let Some(kind) = manifest.kind() else {
                continue;
            };
            let id = &manifest.header.uuid;
            if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                return Err(Error::UnsafePath(id.clone()));
            }
            // O mesmo pacote importado de novo substitui o anterior.
            let target = self.folder(kind)?.join(id);
            extract(&mut zip, file, &names, &root, &target, budget)?;
            done.push(Imported {
                name: if manifest.header.name.starts_with("pack.") {
                    title.to_owned()
                } else {
                    manifest.header.name
                },
                kind,
            });
        }

        // Um .mcaddon costuma ser um zip com vários .mcpack.
        for (index, name) in &names {
            let nested = name.extension().is_some_and(|extension| {
                ["mcpack", "mcaddon", "mcworld"]
                    .iter()
                    .any(|known| extension.eq_ignore_ascii_case(known))
            });
            if !nested || depth >= 2 {
                continue;
            }
            let mut bytes = Vec::new();
            let mut entry = zip.by_index(*index).map_err(zip_error)?;
            copy_limited(&mut entry, &mut bytes, budget, file)?;
            drop(entry);
            let title = name.file_stem().unwrap_or_default().to_string_lossy();
            self.import_from(Cursor::new(bytes), name, &title, depth + 1, budget, done)?;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct Manifest {
    header: Header,
    #[serde(default)]
    modules: Vec<Module>,
}

#[derive(Deserialize)]
struct Header {
    #[serde(default)]
    name: String,
    uuid: String,
}

#[derive(Deserialize)]
struct Module {
    #[serde(rename = "type")]
    kind: String,
}

impl Manifest {
    fn kind(&self) -> Option<PackKind> {
        self.modules
            .iter()
            .find_map(|module| match module.kind.as_str() {
                "resources" => Some(PackKind::Resource),
                "data" | "script" | "client_data" | "javascript" => Some(PackKind::Behavior),
                "skin_pack" => Some(PackKind::Skin),
                _ => None,
            })
    }
}

/// Protons instalados para a Steam, que o umu também sabe usar.
pub fn protons() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let user = home.map(|home| home.join(".local/share/Steam/compatibilitytools.d"));
    let system = PathBuf::from("/usr/share/steam/compatibilitytools.d");
    for dir in user.into_iter().chain([system]) {
        found.extend(
            subfolders(&dir)
                .into_iter()
                .filter(|path| path.join("proton").is_file()),
        );
    }
    found.sort();
    found
}

fn subfolders(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.is_dir())
        .collect()
}

/// Pastas do zip que contêm `marker`, sem as que ficam dentro de outra.
fn roots(names: &[(usize, PathBuf)], marker: &str) -> Vec<(PathBuf, usize)> {
    let mut all: Vec<(PathBuf, usize)> = names
        .iter()
        .filter(|(_, name)| name.file_name().is_some_and(|file| file == marker))
        .map(|(index, name)| (name.parent().unwrap_or(Path::new("")).to_owned(), *index))
        .collect();
    all.sort_by_key(|(root, _)| root.components().count());
    let mut kept: Vec<(PathBuf, usize)> = Vec::new();
    for (root, index) in all {
        if !kept.iter().any(|(parent, _)| root.starts_with(parent)) {
            kept.push((root, index));
        }
    }
    kept
}

/// Extrai para uma pasta temporária e só então põe no lugar.
fn extract<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    file: &Path,
    names: &[(usize, PathBuf)],
    root: &Path,
    target: &Path,
    budget: &mut u64,
) -> Result<()> {
    let parent = target.parent().unwrap_or(target);
    fs::create_dir_all(parent).at(parent)?;
    let staging = parent.join(format!(".tri-{}", millis()));
    let mut write = || -> Result<()> {
        for (index, name) in names {
            let Ok(relative) = name.strip_prefix(root) else {
                continue;
            };
            let path = staging.join(relative);
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir).at(dir)?;
            }
            let mut entry = zip.by_index(*index).map_err(|source| Error::Zip {
                path: file.to_owned(),
                source,
            })?;
            let mut output = fs::File::create(&path).at(&path)?;
            copy_limited(&mut entry, &mut output, budget, &path)?;
        }
        if target.exists() {
            trash::delete(target).map_err(|e| Error::Trash(e.to_string()))?;
        }
        fs::rename(&staging, target).at(target)
    };
    let result = write();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

fn copy_limited(
    input: &mut impl Read,
    output: &mut impl Write,
    budget: &mut u64,
    path: &Path,
) -> Result<()> {
    let copied = std::io::copy(&mut input.take(*budget + 1), output).at(path)?;
    *budget = budget.checked_sub(copied).ok_or(Error::TooBig)?;
    Ok(())
}

fn millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos())
}

fn unique(dir: &Path, title: &str) -> PathBuf {
    let name: String = title
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .take(40)
        .collect();
    let first = dir.join(&name);
    if !name.is_empty() && !first.exists() {
        return first;
    }
    dir.join(format!("{name}-{}", millis()))
}

/// Manifests aceitam comentários `//` e `/* */`, que o JSON não tem.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            match c {
                '\\' => out.extend(chars.next()),
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            _ => {
                in_string = c == '"';
                out.push(c);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "11111111-2222-3333-4444-555555555555";

    fn manifest(kind: &str, uuid: &str) -> String {
        format!(
            "\u{feff}{{ // comentário\n\"header\":{{\"name\":\"A // B\",\"uuid\":\"{uuid}\"}},\"modules\":[{{\"type\":\"{kind}\"}}]}}"
        )
    }

    fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    struct Setup {
        dir: tempfile::TempDir,
        bedrock: Bedrock,
        users: PathBuf,
    }

    fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let users = dir
            .path()
            .join("drive_c/users/steamuser/AppData/Roaming/Minecraft Bedrock/Users");
        for user in ["Shared", "123"] {
            fs::create_dir_all(users.join(user)).unwrap();
        }
        let bedrock = Bedrock {
            prefix: dir.path().display().to_string(),
            ..Bedrock::default()
        };
        Setup {
            dir,
            bedrock,
            users,
        }
    }

    impl Setup {
        fn import(&self, name: &str, bytes: &[u8]) -> Result<Vec<Imported>> {
            let path = self.dir.path().join(name);
            fs::write(&path, bytes).unwrap();
            self.bedrock.import(&path)
        }
    }

    #[test]
    fn addon_with_nested_packs_goes_to_the_shared_folder() {
        let s = setup();
        let resources = manifest("resources", UUID);
        let data = manifest("data", "abc-1");
        let inner = zip(&[
            ("pasta/manifest.json", resources.as_bytes()),
            ("pasta/textures/a.png", b"png"),
        ]);
        let addon = zip(&[("r.mcpack", &inner), ("b/manifest.json", data.as_bytes())]);
        let done = s.import("x.mcaddon", &addon).unwrap();
        assert_eq!(done.len(), 2);
        assert_eq!(done[0].name, "A // B");
        let shared = s.users.join("Shared/games/com.mojang");
        assert!(
            shared
                .join(format!("resource_packs/{UUID}/textures/a.png"))
                .exists()
        );
        assert!(shared.join("behavior_packs/abc-1/manifest.json").exists());
    }

    #[test]
    fn world_goes_to_the_account_and_never_overwrites() {
        let s = setup();
        let pack = manifest("data", UUID);
        let world = zip(&[
            ("level.dat", b"mundo"),
            ("db/CURRENT", b"x"),
            ("behavior_packs/p/manifest.json", pack.as_bytes()),
        ]);
        for _ in 0..2 {
            let done = s.import("Meu mundo.mcworld", &world).unwrap();
            assert_eq!(done.len(), 1);
            assert_eq!(done[0].kind, PackKind::World);
        }
        let worlds = s.users.join("123/games/com.mojang/minecraftWorlds");
        assert_eq!(subfolders(&worlds).len(), 2);
        assert!(worlds.join("Meu-mundo/db/CURRENT").exists());
    }

    #[test]
    fn refuses_bad_files() {
        let s = setup();
        let evil = manifest("data", "../../fora");
        let result = s.import("a.mcpack", &zip(&[("manifest.json", evil.as_bytes())]));
        assert!(matches!(result, Err(Error::UnsafePath(_))));
        let result = s.import("b.mcpack", &zip(&[("nada.txt", b"x")]));
        assert!(matches!(result, Err(Error::NotBedrockContent)));
        assert!(s.import("c.mcpack", b"nao e zip").is_err());

        let mut budget = 3;
        let copied = copy_limited(
            &mut &b"grande"[..],
            &mut Vec::new(),
            &mut budget,
            Path::new("x"),
        );
        assert!(matches!(copied, Err(Error::TooBig)));
    }

    #[test]
    fn asks_to_open_the_game_before_importing() {
        let dir = tempfile::tempdir().unwrap();
        let bedrock = Bedrock {
            prefix: dir.path().display().to_string(),
            ..Bedrock::default()
        };
        let folder = bedrock.folder(PackKind::World);
        assert!(matches!(folder, Err(Error::BedrockSetup(_))));
    }
}
