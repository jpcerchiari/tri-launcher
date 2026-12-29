//! Procura e instala versões novas do launcher enquanto ele está aberto.

use std::{path::PathBuf, sync::Mutex, time::Duration};

use launcher_core::{Result, update};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{AppState, appimage, games};

/// Endereço do release mais novo. Só os builds oficiais o recebem, para que um
/// build local nunca seja trocado.
const URL: Option<&str> = option_env!("TRI_UPDATES");
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Debug, Clone, Default, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Update {
    #[default]
    None,
    Downloading {
        version: String,
    },
    /// O executável já foi trocado; falta reiniciar.
    Ready {
        version: String,
    },
    /// O launcher está em uma pasta que o usuário não pode alterar.
    Available {
        version: String,
        page: String,
    },
}

pub struct Updates {
    exe: PathBuf,
    state: Mutex<Update>,
    /// Uma procura por vez.
    checking: tokio::sync::Mutex<()>,
}

impl Updates {
    /// Criado na abertura: depois da troca, o sistema já não sabe o caminho.
    pub fn new() -> std::io::Result<Self> {
        Ok(Self {
            exe: match appimage::file() {
                Some(file) => file,
                None => std::env::current_exe()?,
            },
            state: Mutex::default(),
            checking: tokio::sync::Mutex::default(),
        })
    }

    pub fn state(&self) -> Update {
        self.state.lock().unwrap().clone()
    }
}

pub fn enabled() -> bool {
    URL.is_some()
}

pub fn start(app: &AppHandle) {
    if !enabled() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            if let Err(e) = check(&app).await {
                eprintln!("a atualização falhou: {e}");
            }
            tokio::time::sleep(EVERY).await;
        }
    });
}

pub async fn check(app: &AppHandle) -> Result<()> {
    let updates = app.state::<Updates>();
    let (Some(url), Ok(_checking)) = (URL, updates.checking.try_lock()) else {
        return Ok(());
    };
    let before = updates.state();
    let current = match &before {
        Update::Ready { version } => version.as_str(),
        _ => env!("CARGO_PKG_VERSION"),
    };
    let set = |update| {
        *updates.state.lock().unwrap() = update;
        games::changed(app);
    };
    let state = app.state::<AppState>();
    let Some(release) = update::latest(&state.downloader, url, current).await? else {
        return Ok(());
    };
    let version = release.version.clone();
    if !update::can_replace(&updates.exe) {
        set(Update::Available {
            version,
            page: release.page,
        });
        return Ok(());
    }
    set(Update::Downloading {
        version: version.clone(),
    });
    let dir = state.paths.root.join("updates");
    let result = update::install(&state.downloader, &release, &dir, &updates.exe).await;
    set(match &result {
        Ok(()) => Update::Ready { version },
        Err(_) => before,
    });
    result
}
