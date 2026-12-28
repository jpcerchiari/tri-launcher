//! Atualização do próprio launcher pelos releases do GitHub.

use std::{
    fs,
    io::{self, Read},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

use flate2::read::GzDecoder;
use serde::Deserialize;
use tokio::process::Command;

use crate::{
    Error, Result,
    bedrock_engine::sha256_of,
    download::{Check, Downloader, Job},
    error::IoContext,
};

const PACKAGE: &str = "tri-launcher-linux-x86_64.tar.gz";
const BINARY: &str = "tri-launcher";
/// Bem acima do tamanho do launcher; só barra um arquivo absurdo.
const MAX_BYTES: u64 = 300 << 20;

/// Um release mais novo que o launcher aberto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// Página do release, para quem não pode atualizar pelo launcher.
    pub page: String,
    url: String,
    size: u64,
    sha256: String,
}

#[derive(Deserialize)]
struct Latest {
    tag_name: String,
    html_url: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

/// O release mais novo, se for mais novo que `current`.
pub async fn latest(downloader: &Downloader, url: &str, current: &str) -> Result<Option<Release>> {
    let latest: Latest = match downloader.json(url).await {
        // Nenhum release publicado ainda.
        Err(Error::Http(e)) if e.status().is_some_and(|status| status == 404) => return Ok(None),
        other => other?,
    };
    let version = latest.tag_name.trim_start_matches('v');
    if parse(version) <= parse(current) {
        return Ok(None);
    }
    let package = latest
        .assets
        .into_iter()
        .find(|asset| asset.name == PACKAGE)
        .ok_or(Error::Update(
            "a versão publicada não contém o pacote para Linux",
        ))?;
    let sha256 = package
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .ok_or(Error::Update(
            "a versão publicada não informa o SHA-256 do pacote",
        ))?;
    Ok(Some(Release {
        version: version.to_owned(),
        page: latest.html_url,
        url: package.browser_download_url,
        size: package.size,
        sha256: sha256.to_ascii_lowercase(),
    }))
}

/// `None`, menor que qualquer versão, para o que não for X.Y.Z.
fn parse(version: &str) -> Option<[u64; 3]> {
    let parts: Vec<u64> = version
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// Se o usuário pode trocar o executável; não pode em `/usr/bin`, por exemplo.
pub fn can_replace(exe: &Path) -> bool {
    let probe = beside(exe);
    fs::write(&probe, b"").is_ok() && fs::remove_file(&probe).is_ok()
}

fn beside(exe: &Path) -> PathBuf {
    exe.with_file_name(".tri-launcher.novo")
}

/// Baixa o release e troca o executável. O launcher aberto não é afetado.
pub async fn install(
    downloader: &Downloader,
    release: &Release,
    dir: &Path,
    exe: &Path,
) -> Result<()> {
    let package = dir.join(PACKAGE);
    // Um pacote de outra versão poderia ter o mesmo tamanho.
    remove(&package)?;
    let job = Job {
        url: release.url.clone(),
        path: package.clone(),
        sha1: None,
        size: Some(release.size),
    };
    downloader.all(&[job], Check::Size, &|_| {}).await?;
    let new = beside(exe);
    let result = async {
        if sha256_of(&package)? != release.sha256 {
            return Err(Error::Corrupted {
                url: release.url.clone(),
            });
        }
        fs::write(&new, unpack(&package)?).at(&new)?;
        fs::set_permissions(&new, fs::Permissions::from_mode(0o755)).at(&new)?;
        // Um launcher que não abre não teria como se consertar.
        if reported_version(&new).await? != release.version {
            return Err(Error::Update(
                "a nova versão não é compatível com este sistema; atualize os pacotes e tente novamente",
            ));
        }
        fs::File::open(&new)
            .and_then(|file| file.sync_all())
            .at(&new)?;
        fs::rename(&new, exe).at(exe)
    }
    .await;
    remove(&package)?;
    if result.is_err() {
        remove(&new)?;
    }
    result
}

fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e).at(path),
        _ => Ok(()),
    }
}

fn unpack(package: &Path) -> Result<Vec<u8>> {
    let file = fs::File::open(package).at(package)?;
    let mut archive = tar::Archive::new(GzDecoder::new(file).take(MAX_BYTES));
    for entry in archive.entries().at(package)? {
        let mut entry = entry.at(package)?;
        let is_binary = entry.header().entry_type().is_file()
            && entry.path().at(package)?.file_name() == Some(BINARY.as_ref());
        if is_binary {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).at(package)?;
            return Ok(bytes);
        }
    }
    Err(Error::Update("o pacote baixado é inválido"))
}

/// Roda `--version`, que só responde se o sistema tiver as bibliotecas certas.
async fn reported_version(exe: &Path) -> Result<String> {
    for attempt in 1.. {
        let output = Command::new(exe)
            .arg("--version")
            .kill_on_drop(true)
            .output();
        match tokio::time::timeout(Duration::from_secs(20), output).await {
            Ok(Ok(output)) => {
                return Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned());
            }
            // Outro processo pode ter herdado o arquivo ainda aberto para escrita.
            Ok(Err(e)) if e.kind() == io::ErrorKind::ExecutableFileBusy && attempt < 10 => {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            // Arquitetura errada, por exemplo.
            _ => break,
        }
    }
    Ok(String::new())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use flate2::{Compression, write::GzEncoder};
    use sha2::{Digest, Sha256};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    use super::*;

    fn package(script: &str) -> Vec<u8> {
        let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (name, text) in [("icon.svg", "<svg/>"), (BINARY, script)] {
            let mut header = tar::Header::new_gnu();
            header.set_size(text.len() as u64);
            header.set_mode(0o644);
            tar.append_data(&mut header, format!("pasta/{name}"), text.as_bytes())
                .unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    /// Serve um release falso e devolve o endereço dele.
    async fn serve(tag: &str, package: Vec<u8>, digest: Option<String>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let latest = serde_json::json!({
            "tag_name": tag,
            "html_url": "https://exemplo/release",
            "assets": [{
                "name": PACKAGE,
                "browser_download_url": format!("{base}/pacote"),
                "size": package.len(),
                "digest": digest,
            }],
        });
        let pages = HashMap::from([
            ("/latest", latest.to_string().into_bytes()),
            ("/pacote", package),
        ]);
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = vec![0; 4096];
                let n = socket.read(&mut request).await.unwrap();
                let request = String::from_utf8_lossy(&request[..n]).into_owned();
                let path = request.split(' ').nth(1).unwrap_or_default();
                let (status, body) = match pages.get(path) {
                    Some(body) => ("200 OK", body.as_slice()),
                    None => ("404 Not Found", &b""[..]),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(body).await;
            }
        });
        base
    }

    fn digest(bytes: &[u8]) -> Option<String> {
        let hash = Sha256::digest(bytes);
        let hex: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
        Some(format!("sha256:{hex}"))
    }

    /// Tenta atualizar da 0.2.0 e devolve o resultado e o executável final.
    async fn update(script: &str, digest: Option<String>) -> (Result<()>, String) {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join(BINARY);
        fs::write(&exe, "antigo").unwrap();
        let base = serve("v0.10.0", package(script), digest).await;
        let downloader = Downloader::new().unwrap();
        let result = async {
            let release = latest(&downloader, &format!("{base}/latest"), "0.2.0")
                .await?
                .expect("há uma versão nova");
            assert_eq!(release.version, "0.10.0");
            install(&downloader, &release, &dir.path().join("baixados"), &exe).await
        }
        .await;
        assert!(!beside(&exe).exists());
        (result, fs::read_to_string(&exe).unwrap())
    }

    const GOOD: &str = "#!/bin/sh\necho 0.10.0\n";

    #[tokio::test]
    async fn replaces_the_executable_with_the_new_version() {
        let (result, exe) = update(GOOD, digest(&package(GOOD))).await;
        result.unwrap();
        assert_eq!(exe, GOOD);
    }

    #[tokio::test]
    async fn keeps_the_old_one_when_the_new_is_unsafe() {
        let broken = "#!/bin/sh\nexit 127\n";
        for (script, digest) in [
            (GOOD, digest(b"outro")),
            (GOOD, None),
            (broken, digest(&package(broken))),
        ] {
            let (result, exe) = update(script, digest).await;
            assert!(result.is_err());
            assert_eq!(exe, "antigo");
        }
    }

    #[tokio::test]
    async fn ignores_same_older_and_missing_releases() {
        let base = serve("v0.2.0", Vec::new(), None).await;
        let downloader = Downloader::new().unwrap();
        let found = async |page: &str, current: &str| {
            latest(&downloader, &format!("{base}/{page}"), current)
                .await
                .unwrap()
        };
        assert_eq!(found("latest", "0.2.0").await, None);
        assert_eq!(found("latest", "0.10.0").await, None);
        assert_eq!(found("nada", "0.1.0").await, None);
    }

    #[test]
    fn knows_when_it_cannot_replace() {
        let dir = tempfile::tempdir().unwrap();
        assert!(can_replace(&dir.path().join(BINARY)));
        assert!(!can_replace(&dir.path().join("nao-existe").join(BINARY)));
    }
}
