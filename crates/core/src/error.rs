use std::{
    io,
    path::{Path, PathBuf},
};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("não foi possível acessar {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("falha de rede: {0}")]
    Http(#[from] reqwest::Error),
    #[error("resposta inesperada de {origin}: {source}")]
    Json {
        origin: String,
        source: serde_json::Error,
    },
    #[error("o arquivo baixado de {url} veio corrompido")]
    Corrupted { url: String },
    #[error("caminho inseguro em um arquivo do jogo: {0}")]
    UnsafePath(String),
    #[error("arquivo compactado inválido em {path}: {source}")]
    Zip {
        path: PathBuf,
        source: zip::result::ZipError,
    },
    #[error("a versão {0} não existe")]
    UnknownVersion(String),
    #[error("a versão {version} não informa {field}")]
    IncompleteVersion {
        version: String,
        field: &'static str,
    },
    #[error("não há Java \"{0}\" disponível para este computador")]
    NoRuntime(String),
    #[error("esta versão do Minecraft precisa do programa xrandr; no Arch, instale xorg-xrandr")]
    MissingXrandr,
}

/// Anexa o caminho a erros de E/S, que sozinhos não dizem qual arquivo falhou.
pub trait IoContext<T> {
    fn at(self, path: &Path) -> Result<T>;
}

impl<T> IoContext<T> for io::Result<T> {
    fn at(self, path: &Path) -> Result<T> {
        self.map_err(|source| Error::Io {
            path: path.to_owned(),
            source,
        })
    }
}
