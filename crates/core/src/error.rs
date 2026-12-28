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
    #[error("a instalação do loader falhou em {step}: {details}")]
    LoaderInstall { step: String, details: String },
    #[error("{0} não tem uma versão para este Minecraft e este loader")]
    NoCompatibleVersion(String),
    #[error("esta instância precisa de um loader (Fabric, NeoForge…) para usar mods")]
    NeedsLoader,
    #[error("o modpack pede {0} de um site não permitido")]
    ForbiddenSource(String),
    #[error("{0}")]
    BedrockSetup(&'static str),
    #[error("{0}")]
    Update(&'static str),
    #[error("o arquivo não tem nenhum pacote ou mundo de Bedrock")]
    NotBedrockContent,
    #[error("o conteúdo do arquivo é grande demais")]
    TooBig,
    #[error("não foi possível ler a imagem")]
    BadImage,
    #[error("o servidor não respondeu")]
    ServerOffline,
    #[error("a instância não existe mais")]
    UnknownInstance,
    #[error("dê um nome à instância")]
    EmptyName,
    #[error("não foi possível mover para a lixeira: {0}")]
    Trash(String),
    #[error("não foi possível usar o chaveiro do sistema: {0}")]
    Keyring(#[from] keyring::Error),
    #[error("o login ainda não está configurado neste build")]
    LoginUnavailable,
    #[error("o código expirou; tente entrar de novo")]
    LoginExpired,
    #[error("o login foi recusado: {0}")]
    LoginRefused(String),
    #[error("a sessão expirou; entre de novo na conta")]
    SessionExpired,
    #[error("esta conta não tem o Minecraft Java")]
    NoGame,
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
