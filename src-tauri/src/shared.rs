//! Mantém em dia os modpacks compartilhados: publica as mudanças de quem
//! compartilha e instala as que chegam.

use std::{
    collections::HashMap,
    path::Path,
    time::{Duration, Instant},
};

use launcher_core::{Result, friends::Due};
use tauri::{AppHandle, Manager};
use tokio::sync::Notify;

use crate::{
    AppState,
    games::{self, Reservation, Status},
    notices, overlay,
};

/// Intervalo entre as conferências, para o que não avisa que mudou.
const CHECK: Duration = Duration::from_secs(30);
/// Várias mudanças seguidas viram uma só versão.
const QUIET: Duration = Duration::from_secs(3);
/// Espera depois de uma falha, que costuma ser falta de internet.
const RETRY: Duration = Duration::from_secs(120);

#[derive(Default)]
pub struct Shared {
    changed: Notify,
}

impl Shared {
    /// Algo mudou nas instâncias ou chegou uma versão.
    pub fn wake(&self) {
        self.changed.notify_one();
    }
}

pub fn start(app: &AppHandle) {
    let peers = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            if peers.get_webview_window("main").is_some() || overlay::is_open(&peers) {
                let state = peers.state::<AppState>();
                // Sem internet na abertura, tenta de novo depois.
                if let Err(e) = state.friends.start_packs().await {
                    eprintln!("{e}");
                }
                state.friends.sync_packs().await;
            }
            tokio::time::sleep(CHECK).await;
        }
    });
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut failed = HashMap::new();
        loop {
            let shared = app.state::<Shared>();
            if tokio::time::timeout(CHECK, shared.changed.notified())
                .await
                .is_ok()
            {
                tokio::time::sleep(QUIET).await;
            }
            publish(&app, &mut failed).await;
            install(&app, &mut failed).await;
        }
    });
}

type Failed = HashMap<String, Instant>;

fn waiting(failed: &Failed, id: &str) -> bool {
    failed.get(id).is_some_and(|at| at.elapsed() < RETRY)
}

async fn publish(app: &AppHandle, failed: &mut Failed) {
    let state = app.state::<AppState>();
    forget_deleted(&state);
    for (id, print) in state.friends.owned() {
        // No meio de uma instalação, o conteúdo ainda não é o final.
        if waiting(failed, &id) || state.games.status().get(&id) == Some(&Status::Installing) {
            continue;
        }
        let done = async {
            if state.content.shared_print(&id).await? != print {
                state.content.publish(&state.friends, &id).await?;
            }
            Ok(())
        };
        note(failed, id.clone(), done.await);
    }
}

/// Larga o modpack de uma instância apagada fora do launcher. Se nem a pasta
/// das instâncias existe, ela pode estar em um disco desconectado.
fn forget_deleted(state: &AppState) {
    for pack in state.friends.view().packs {
        let Ok(dir) = state.instances.dir(&pack.instance) else {
            continue;
        };
        if !dir.exists()
            && dir.parent().is_some_and(Path::exists)
            && let Err(e) = state.friends.leave(&pack.instance)
        {
            eprintln!("{e}");
        }
    }
}

async fn install(app: &AppHandle, failed: &mut Failed) {
    let state = app.state::<AppState>();
    for due in state.friends.due() {
        let id = due.instance.clone();
        // Com o jogo aberto, a versão espera ele fechar.
        if waiting(failed, &id) || state.games.status().contains_key(&id) {
            continue;
        }
        let Some(_reservation) = Reservation::new(app, &id) else {
            continue;
        };
        let done = apply(app, &due).await;
        note(failed, id, done);
    }
}

fn note(failed: &mut Failed, id: String, done: Result<()>) {
    match done {
        Ok(()) => {
            failed.remove(&id);
        }
        Err(e) => {
            eprintln!("modpack compartilhado de {id}: {e}");
            failed.insert(id, Instant::now());
        }
    }
}

async fn apply(app: &AppHandle, due: &Due) -> Result<()> {
    let state = app.state::<AppState>();
    let id = &due.instance;
    let name = state.instances.get(id)?.name;
    let send = games::reporter(app, id);
    let report = |progress| send("content", progress);
    let _live = state.live.lock().await;
    let done = state.content.apply_shared(&state.friends, due, &report);
    let changed = done.await?;
    if due.manifest.closed {
        notices::show(
            app,
            format!("{name} não é mais compartilhado"),
            "A instância continua disponível",
        );
    } else if changed {
        notices::show(
            app,
            format!("{name} foi atualizado"),
            "Modpack compartilhado",
        );
    }
    Ok(())
}

/// Instala, antes de abrir o jogo, uma versão que já chegou. Se não der, a
/// atual continua valendo.
pub async fn catch_up(app: &AppHandle, id: &str) {
    let due = app.state::<AppState>().friends.due();
    for due in due.iter().filter(|due| due.instance == id) {
        if let Err(e) = apply(app, due).await {
            eprintln!("modpack compartilhado de {id}: {e}");
        }
    }
}
