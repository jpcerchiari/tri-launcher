use std::{
    io,
    path::{Path, PathBuf},
};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("não foi possível acessar {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("{}", connection(.0))]
    Http(#[from] reqwest::Error),
    #[error("resposta inesperada de {origin}: {source}")]
    Json {
        origin: String,
        source: serde_json::Error,
    },
    #[error("o arquivo baixado de {url} está corrompido")]
    Corrupted { url: String },
    #[error("caminho inseguro em um arquivo do jogo: {0}")]
    UnsafePath(String),
    #[error("arquivo compactado inválido em {path}: {source}")]
    Zip {
        path: PathBuf,
        source: zip::result::ZipError,
    },
    #[error("a versão {0} não foi encontrada")]
    UnknownVersion(String),
    #[error("a versão {version} não informa {field}")]
    IncompleteVersion {
        version: String,
        field: &'static str,
    },
    #[error("o Java \"{0}\" não está disponível para este sistema")]
    NoRuntime(String),
    #[error("esta versão do Minecraft requer o xrandr (pacote xorg-xrandr no Arch Linux)")]
    MissingXrandr,
    #[error("a instalação do loader falhou em {step}: {details}")]
    LoaderInstall { step: String, details: String },
    #[error("{0} não é compatível com a versão do Minecraft e o loader desta instância")]
    NoCompatibleVersion(String),
    #[error("mods exigem uma instância com loader (Fabric, Quilt, NeoForge ou Forge)")]
    NeedsLoader,
    #[error("o modpack solicita {0} de uma origem não permitida")]
    ForbiddenSource(String),
    #[error("{0}")]
    BedrockSetup(&'static str),
    #[error("{0}")]
    Update(&'static str),
    #[error("{0}")]
    ShareCode(&'static str),
    #[error("{0}")]
    Friends(&'static str),
    #[error("o arquivo não contém pacotes ou mundos do Bedrock")]
    NotBedrockContent,
    #[error("o arquivo excede o tamanho permitido")]
    TooBig,
    #[error("não foi possível ler a imagem")]
    BadImage,
    #[error("skin inválida: use um PNG de 64x64 ou 64x32 pixels")]
    BadSkin,
    #[error("jogador não encontrado: {0}")]
    UnknownPlayer(String),
    #[error("limite de alterações atingido; tente novamente em alguns minutos")]
    TooManyRequests,
    #[error("este item faz parte do modpack e não pode ser alterado")]
    PackItem,
    #[error("o servidor não respondeu")]
    ServerOffline,
    #[error("a instância não foi encontrada")]
    UnknownInstance,
    #[error("informe um nome para a instância")]
    EmptyName,
    #[error("não foi possível mover para a lixeira: {0}")]
    Trash(String),
    #[error(
        "não foi possível acessar o chaveiro do sistema; verifique se o gnome-keyring ou o KWallet está em execução"
    )]
    Keyring(#[from] keyring::Error),
    #[error("login indisponível nesta compilação")]
    LoginUnavailable,
    #[error("o código expirou; inicie o login novamente")]
    LoginExpired,
    #[error("o login foi recusado: {0}")]
    LoginRefused(String),
    #[error("a sessão expirou; entre na conta novamente")]
    SessionExpired,
    #[error("esta conta não possui o Minecraft: Java Edition")]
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

/// O que houve em um pedido, sem o texto em inglês do `reqwest`.
fn connection(error: &reqwest::Error) -> String {
    let host = error.url().and_then(|url| url.host_str());
    let host = host.unwrap_or("o servidor");
    match error.status() {
        Some(status) => format!("{host} respondeu com o erro {}", status.as_u16()),
        None if error.is_connect() || error.is_timeout() => {
            format!("sem resposta de {host}; verifique sua conexão com a internet")
        }
        None => format!("a conexão com {host} foi interrompida"),
    }
}
