//! Instala e abre o Bedrock com o BedrockOnLinux (MIT), que o launcher baixa.
//!
//! Ele baixa o jogo da Microsoft com a conta do dono, em uma página de login da
//! própria Microsoft. Fica em uma pasta só nossa (`BOL_HOME`), sem tocar em
//! outra instalação dele que já exista.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Stdio,
};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::process::{Child, Command};

use crate::{
    Error, Result,
    download::{Check, Downloader, Job, Progress},
    error::IoContext,
    install::blocking,
    paths::Paths,
};

/// A CLI usada aqui foi lida nesta versão. Ao trocá-la, confira os comandos.
const VERSION: &str = "3.0.4";
const RELEASES: &str = "https://github.com/Wyze3306/BedrockOnLinux/releases/download";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Página de login da Microsoft; não faz nada se já houver conta.
    Login,
    /// Baixa ou atualiza o jogo e o que ele precisa para abrir.
    Setup,
    Play,
    /// Pede para o jogo fechar, dando tempo de salvar o mundo.
    Close,
}

#[derive(Debug, Clone)]
pub struct Managed {
    root: PathBuf,
    releases: String,
}

impl Managed {
    pub fn new(paths: &Paths) -> Self {
        Self {
            root: paths.root.join("bedrock"),
            releases: RELEASES.to_owned(),
        }
    }

    fn app(&self) -> PathBuf {
        self.root.join("app").join(VERSION)
    }

    pub fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    /// Prefixo do Wine, onde ficam mundos e pacotes.
    pub fn prefix(&self) -> PathBuf {
        self.home().join("compatdata")
    }

    /// O motor está aqui e já baixou um jogo.
    pub fn installed(&self) -> bool {
        #[derive(Default, Deserialize)]
        struct Settings {
            #[serde(default)]
            game_dir: Option<PathBuf>,
        }
        let settings: Settings = fs::read(self.home().join("settings.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        self.app().join("AppRun").is_file() && settings.game_dir.is_some_and(|dir| dir.is_dir())
    }

    /// Baixa o motor, confere o SHA-256 publicado com ele e o extrai, para não
    /// depender do FUSE.
    pub async fn fetch(
        &self,
        downloader: &Downloader,
        report: &(dyn Fn(Progress) + Sync),
    ) -> Result<()> {
        if self.app().join("AppRun").is_file() {
            return Ok(());
        }
        let name = format!("BedrockOnLinux-{VERSION}-x86_64.AppImage");
        let base = format!("{}/v{VERSION}", self.releases);
        let url = format!("{base}/{name}");
        let sums = downloader
            .text(&format!("{base}/BedrockOnLinux-{VERSION}-SHA256SUMS"))
            .await?;
        let expected = checksum(&sums, &name).ok_or_else(|| Error::Corrupted {
            url: format!("{base}/BedrockOnLinux-{VERSION}-SHA256SUMS"),
        })?;
        let image = self.root.join(&name);
        let job = Job {
            url: url.clone(),
            path: image.clone(),
            sha1: None,
            size: None,
        };
        downloader.all(&[job], Check::Size, report).await?;
        let app = self.app();
        blocking(move || {
            if sha256_of(&image)? != expected {
                fs::remove_file(&image).at(&image)?;
                return Err(Error::Corrupted { url });
            }
            extract(&image, &app)?;
            fs::remove_file(&image).at(&image)
        })
        .await
    }

    pub fn run(&self, step: Step) -> Result<Child> {
        let args: &[&str] = match step {
            Step::Login => &["store-login"],
            Step::Setup => &["setup", "--mc", "release"],
            Step::Play => &["play"],
            Step::Close => &["instances", "close", "--all"],
        };
        let app = self.app().join("AppRun");
        let home = self.home();
        fs::create_dir_all(&home).at(&home)?;
        Command::new(&app)
            .args(args)
            .env("BOL_HOME", &home)
            .env("BOL_LANG", "pt_BR")
            // Ajuste da nossa janela, que não deve valer para a de login dele.
            .env_remove("WEBKIT_DISABLE_DMABUF_RENDERER")
            .env_remove("JSC_useJIT")
            .current_dir(&home)
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .at(&app)
    }

    /// Espaço já ocupado, que mostra o andamento de um download de gigabytes.
    pub fn size(&self) -> u64 {
        size_of(&self.home())
    }
}

/// Mensagem de erro do motor, sem o rótulo do nível.
pub fn error_line(line: &str) -> Option<&str> {
    line.strip_prefix("error").map(str::trim)
}

fn checksum(list: &str, name: &str) -> Option<String> {
    list.lines().find_map(|line| {
        let (hash, listed) = line.trim().split_once("  ")?;
        let valid = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
        (valid && listed.trim_start_matches('*') == name).then(|| hash.to_ascii_lowercase())
    })
}

pub(crate) fn sha256_of(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).at(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let n = file.read(&mut buffer).at(path)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn extract(image: &Path, app: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(image, fs::Permissions::from_mode(0o755)).at(image)?;
    let staging = app.with_extension("tmp");
    if staging.exists() {
        fs::remove_dir_all(&staging).at(&staging)?;
    }
    fs::create_dir_all(&staging).at(&staging)?;
    let status = std::process::Command::new(image)
        .arg("--appimage-extract")
        .current_dir(&staging)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .at(image)?;
    let extracted = staging.join("squashfs-root");
    if !status.success() || !extracted.join("AppRun").is_file() {
        return Err(Error::BedrockSetup(
            "Não foi possível extrair os componentes do Bedrock.",
        ));
    }
    fs::rename(&extracted, app).at(app)?;
    fs::remove_dir_all(&staging).at(&staging)
}

fn size_of(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| match entry.file_type() {
            // Links do Wine apontam para fora da pasta.
            Ok(kind) if kind.is_dir() => size_of(&entry.path()),
            Ok(kind) if kind.is_file() => entry.metadata().map_or(0, |data| data.len()),
            _ => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    /// Faz o papel do AppImage: extrai um AppRun que mostra o que recebeu.
    const IMAGE: &str = r#"#!/bin/sh
[ "$1" = --appimage-extract ] || exit 1
mkdir squashfs-root
printf '#!/bin/sh\necho "$@|$BOL_HOME"\n' > squashfs-root/AppRun
chmod +x squashfs-root/AppRun
"#;

    async fn serve(sums: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut request = [0; 2048];
                let n = stream.read(&mut request).await.unwrap();
                let path = String::from_utf8_lossy(&request[..n]);
                let body = if path.contains("SHA256SUMS") {
                    &sums
                } else {
                    IMAGE
                };
                let head = format!(
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all((head + body).as_bytes()).await;
            }
        });
        address
    }

    async fn managed(dir: &Path, hash: &str) -> Managed {
        let sums = format!("{hash}  BedrockOnLinux-{VERSION}-x86_64.AppImage\n");
        Managed {
            root: dir.join("bedrock"),
            releases: serve(sums).await,
        }
    }

    #[tokio::test]
    async fn installs_a_verified_engine_in_its_own_home() {
        let dir = tempfile::tempdir().unwrap();
        let hash: String = Sha256::digest(IMAGE)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let engine = managed(dir.path(), &hash).await;
        engine
            .fetch(&Downloader::new().unwrap(), &|_| {})
            .await
            .unwrap();
        let output = engine.run(Step::Setup).unwrap().wait_with_output().await;
        let expected = format!("setup --mc release|{}\n", engine.home().display());
        assert_eq!(String::from_utf8(output.unwrap().stdout).unwrap(), expected);

        assert!(!engine.installed());
        let game = engine.home().join("games/x");
        fs::create_dir_all(&game).unwrap();
        let settings = serde_json::json!({ "game_dir": game, "outra": 1 });
        fs::write(engine.home().join("settings.json"), settings.to_string()).unwrap();
        assert!(engine.installed());
    }

    #[tokio::test]
    async fn never_runs_an_engine_with_the_wrong_hash() {
        let dir = tempfile::tempdir().unwrap();
        let engine = managed(dir.path(), &"0".repeat(64)).await;
        let result = engine.fetch(&Downloader::new().unwrap(), &|_| {}).await;
        assert!(matches!(result, Err(Error::Corrupted { .. })));
        assert!(!engine.app().exists());
    }

    #[test]
    fn reads_the_checksum_list() {
        let hash = "A".repeat(64);
        let list = format!("curto  a\n{hash}  *a\n");
        assert_eq!(checksum(&list, "a"), Some("a".repeat(64)));
        assert_eq!(checksum(&list, "b"), None);
        assert_eq!(error_line("error  sem conta"), Some("sem conta"));
        assert_eq!(error_line("info   ok"), None);
    }
}
