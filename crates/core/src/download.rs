//! Downloads paralelos com conferência de hash e retomada.

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use futures_util::{StreamExt, TryStreamExt, stream::FuturesUnordered};
use reqwest::{StatusCode, header};
use serde::de::DeserializeOwned;
use sha1::{Digest, Sha1};
use tokio::{
    fs,
    io::{AsyncReadExt, AsyncWriteExt},
};

use crate::{Error, Result, error::IoContext};

const PARALLEL: usize = 16;
const ATTEMPTS: u32 = 4;

#[derive(Debug, Clone)]
pub struct Job {
    pub url: String,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

/// Como tratar arquivos que já estão no disco.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// Confere só o tamanho. Basta no dia a dia: um arquivo só recebe o nome
    /// final depois de ter o hash conferido.
    Size,
    /// Confere o hash de tudo, para reparar uma instalação.
    Hash,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    pub done_files: u64,
    pub total_files: u64,
    pub done_bytes: u64,
}

#[derive(Clone)]
pub struct Downloader {
    client: reqwest::Client,
}

impl Downloader {
    pub fn new() -> Result<Self> {
        let client = reqwest::Client::builder()
            .user_agent(concat!("tri-launcher/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self { client })
    }

    pub fn client(&self) -> &reqwest::Client {
        &self.client
    }

    pub async fn json<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        parse(url, &self.bytes(url).await?)
    }

    /// Como `json`, para o que já tem uma cópia no disco: uma tentativa curta.
    pub async fn fresh_json<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        let request = self.client.get(url).timeout(Duration::from_secs(5));
        let response = request.send().await?.error_for_status()?;
        parse(url, &response.bytes().await?)
    }

    pub async fn text(&self, url: &str) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.bytes(url).await?).into_owned())
    }

    async fn bytes(&self, url: &str) -> Result<Vec<u8>> {
        let mut attempt = 1;
        loop {
            let result = async {
                let response = self.client.get(url).send().await?;
                response.error_for_status()?.bytes().await
            }
            .await;
            match result {
                Ok(bytes) => return Ok(bytes.into()),
                Err(e) if attempt < ATTEMPTS && is_transient(&e) => backoff(attempt).await,
                Err(e) => return Err(e.into()),
            }
            attempt += 1;
        }
    }

    /// Baixa um JSON para o disco (se preciso) e o interpreta.
    pub async fn json_file<T: DeserializeOwned>(&self, job: &Job, check: Check) -> Result<T> {
        self.file(job, check, &|_| {}).await?;
        let bytes = fs::read(&job.path).await.at(&job.path)?;
        parse(&job.url, &bytes)
    }

    pub async fn all(
        &self,
        jobs: &[Job],
        check: Check,
        on_progress: &(dyn Fn(Progress) + Sync),
    ) -> Result<()> {
        let done_files = AtomicU64::new(0);
        let done_bytes = AtomicU64::new(0);
        let report = || {
            on_progress(Progress {
                done_files: done_files.load(Ordering::Relaxed),
                total_files: jobs.len() as u64,
                done_bytes: done_bytes.load(Ordering::Relaxed),
            });
        };
        let add_bytes = |n: u64| {
            done_bytes.fetch_add(n, Ordering::Relaxed);
            report();
        };
        let mut tasks = FuturesUnordered::new();
        for job in jobs {
            if tasks.len() == PARALLEL {
                tasks.try_next().await?;
            }
            let (add_bytes, done_files, report) = (&add_bytes, &done_files, &report);
            tasks.push(async move {
                self.file(job, check, add_bytes).await?;
                done_files.fetch_add(1, Ordering::Relaxed);
                report();
                Ok::<_, Error>(())
            });
        }
        while tasks.try_next().await?.is_some() {}
        Ok(())
    }

    async fn file(&self, job: &Job, check: Check, on_bytes: &(dyn Fn(u64) + Sync)) -> Result<()> {
        if is_valid(job, check).await? {
            return Ok(());
        }
        if let Some(dir) = job.path.parent() {
            fs::create_dir_all(dir).await.at(dir)?;
        }
        let mut attempt = 1;
        loop {
            match self.attempt(job, on_bytes).await {
                Err(Error::Http(e)) if attempt < ATTEMPTS && is_transient(&e) => {
                    backoff(attempt).await;
                }
                Err(Error::Corrupted { .. }) if attempt < ATTEMPTS => {}
                other => return other,
            }
            attempt += 1;
        }
    }

    async fn attempt(&self, job: &Job, on_bytes: &(dyn Fn(u64) + Sync)) -> Result<()> {
        let mut name = job.path.file_name().unwrap_or_default().to_owned();
        name.push(".part");
        let part = job.path.with_file_name(name);

        // Sem hash não há como saber se o pedaço antigo ainda serve.
        let mut hasher = Sha1::new();
        let mut have = 0;
        if job.sha1.is_some() && fs::try_exists(&part).await.at(&part)? {
            have = hash_into(&mut hasher, &part).await?;
        }

        let mut request = self.client.get(&job.url);
        if have > 0 {
            request = request.header(header::RANGE, format!("bytes={have}-"));
        }
        let response = request.send().await?;
        if response.status() == StatusCode::RANGE_NOT_SATISFIABLE {
            // O pedaço já tinha o arquivo inteiro, ou mais do que ele.
            return finish(job, &part, hasher).await;
        }
        let response = response.error_for_status()?;
        let resuming = response.status() == StatusCode::PARTIAL_CONTENT;
        if !resuming {
            hasher = Sha1::new();
        }

        let mut file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(resuming)
            .truncate(!resuming)
            .open(&part)
            .await
            .at(&part)?;
        let mut body = response.bytes_stream();
        while let Some(chunk) = body.next().await {
            let chunk = match chunk {
                Ok(chunk) => chunk,
                Err(e) => {
                    file.flush().await.at(&part)?;
                    return Err(e.into());
                }
            };
            file.write_all(&chunk).await.at(&part)?;
            hasher.update(&chunk);
            on_bytes(chunk.len() as u64);
        }
        file.flush().await.at(&part)?;
        drop(file);
        finish(job, &part, hasher).await
    }
}

async fn finish(job: &Job, part: &Path, hasher: Sha1) -> Result<()> {
    if job.sha1.as_ref().is_some_and(|want| *want != hex(hasher)) {
        fs::remove_file(part).await.at(part)?;
        return Err(Error::Corrupted {
            url: job.url.clone(),
        });
    }
    fs::rename(part, &job.path).await.at(&job.path)
}

async fn is_valid(job: &Job, check: Check) -> Result<bool> {
    let meta = match fs::metadata(&job.path).await {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e).at(&job.path),
    };
    if !meta.is_file() || job.size.is_some_and(|size| size != meta.len()) {
        return Ok(false);
    }
    match (&job.sha1, check) {
        (Some(want), Check::Hash) => {
            let mut hasher = Sha1::new();
            hash_into(&mut hasher, &job.path).await?;
            Ok(*want == hex(hasher))
        }
        _ => Ok(true),
    }
}

pub(crate) async fn sha1_of(path: &Path) -> Result<String> {
    let mut hasher = Sha1::new();
    hash_into(&mut hasher, path).await?;
    Ok(hex(hasher))
}

async fn hash_into(hasher: &mut Sha1, path: &Path) -> Result<u64> {
    let mut file = fs::File::open(path).await.at(path)?;
    let mut buffer = vec![0; 64 * 1024];
    let mut total = 0;
    loop {
        let n = file.read(&mut buffer).await.at(path)?;
        if n == 0 {
            return Ok(total);
        }
        hasher.update(&buffer[..n]);
        total += n as u64;
    }
}

fn hex(hasher: Sha1) -> String {
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn parse<T: DeserializeOwned>(origin: &str, bytes: &[u8]) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|source| Error::Json {
        origin: origin.to_owned(),
        source,
    })
}

fn is_transient(error: &reqwest::Error) -> bool {
    error.status().is_none_or(|status| {
        status.is_server_error()
            || status == StatusCode::TOO_MANY_REQUESTS
            || status == StatusCode::REQUEST_TIMEOUT
    })
}

async fn backoff(attempt: u32) {
    tokio::time::sleep(Duration::from_millis(400 * 2u64.pow(attempt))).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::net::TcpListener;

    const BODY: &[u8] = b"conteudo do arquivo";

    fn sha(bytes: &[u8]) -> String {
        let mut hasher = Sha1::new();
        hasher.update(bytes);
        hex(hasher)
    }

    /// Servidor mínimo que entende Range e guarda os pedidos recebidos.
    async fn serve(body: &'static [u8]) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/f", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buffer = [0; 4096];
                let n = socket.read(&mut buffer).await.unwrap();
                let request = String::from_utf8_lossy(&buffer[..n]).to_lowercase();
                let from = request
                    .split("range: bytes=")
                    .nth(1)
                    .and_then(|rest| rest.split('-').next()?.parse::<usize>().ok());
                log.lock().unwrap().push(request);
                let (status, slice) = match from {
                    Some(from) => ("206 Partial Content", &body[from..]),
                    None => ("200 OK", body),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    slice.len()
                );
                socket.write_all(head.as_bytes()).await.unwrap();
                socket.write_all(slice).await.unwrap();
            }
        });
        (url, seen)
    }

    fn job(url: String, path: PathBuf, content: &[u8]) -> Job {
        Job {
            url,
            path,
            sha1: Some(sha(content)),
            size: Some(content.len() as u64),
        }
    }

    #[tokio::test]
    async fn resumes_a_partial_download() {
        let dir = tempfile::tempdir().unwrap();
        let (url, seen) = serve(BODY).await;
        let job = job(url, dir.path().join("f"), BODY);
        std::fs::write(dir.path().join("f.part"), &BODY[..5]).unwrap();
        Downloader::new()
            .unwrap()
            .all(std::slice::from_ref(&job), Check::Size, &|_| {})
            .await
            .unwrap();
        assert_eq!(std::fs::read(&job.path).unwrap(), BODY);
        assert!(seen.lock().unwrap()[0].contains("range: bytes=5-"));
    }

    #[tokio::test]
    async fn recovers_from_a_damaged_part() {
        let dir = tempfile::tempdir().unwrap();
        let (url, seen) = serve(BODY).await;
        let job = job(url, dir.path().join("f"), BODY);
        std::fs::write(dir.path().join("f.part"), b"lixo!").unwrap();
        Downloader::new()
            .unwrap()
            .all(std::slice::from_ref(&job), Check::Size, &|_| {})
            .await
            .unwrap();
        assert_eq!(std::fs::read(&job.path).unwrap(), BODY);
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn never_installs_a_file_with_the_wrong_hash() {
        let dir = tempfile::tempdir().unwrap();
        let (url, _) = serve(BODY).await;
        let mut job = job(url, dir.path().join("f"), b"outro");
        job.size = None;
        let result = Downloader::new()
            .unwrap()
            .all(std::slice::from_ref(&job), Check::Size, &|_| {})
            .await;
        assert!(matches!(result, Err(Error::Corrupted { .. })));
        assert!(!job.path.exists());
    }

    #[tokio::test]
    async fn hash_check_repairs_a_changed_file() {
        let dir = tempfile::tempdir().unwrap();
        let (url, seen) = serve(BODY).await;
        let job = job(url, dir.path().join("f"), BODY);
        std::fs::write(&job.path, b"conteudo do ARQUIVO").unwrap();
        let downloader = Downloader::new().unwrap();
        let jobs = std::slice::from_ref(&job);
        downloader.all(jobs, Check::Size, &|_| {}).await.unwrap();
        assert!(seen.lock().unwrap().is_empty());
        downloader.all(jobs, Check::Hash, &|_| {}).await.unwrap();
        assert_eq!(std::fs::read(&job.path).unwrap(), BODY);
    }
}
