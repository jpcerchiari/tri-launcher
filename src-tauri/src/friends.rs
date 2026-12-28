//! Liga os amigos ao resto do launcher: conta, avisos e presença.

use std::{path::Path, time::Duration};

use launcher_core::{
    Result,
    friends::{Card, Event, Friends},
};
use tauri::{AppHandle, Manager};

use crate::{AppState, games, overlay};

/// Intervalo entre as consultas a quem está online.
const REFRESH: Duration = Duration::from_secs(30);

pub fn open(app: &AppHandle, config_dir: &Path) -> Result<Friends> {
    let (account, events) = (app.clone(), app.clone());
    Friends::new(
        config_dir.join("friends.json"),
        Box::new(move || card(&account)),
        Box::new(move |event| handle(&events, event)),
    )
}

/// Conecta, se ativado, e acompanha os amigos enquanto a janela existe.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        loop {
            if state.friends.enabled()
                && (app.get_webview_window("main").is_some() || overlay::is_open(&app))
            {
                // Sem internet na abertura, tenta de novo depois.
                if let Err(e) = state.friends.start().await {
                    eprintln!("{e}");
                }
                state.friends.refresh().await;
            }
            tokio::time::sleep(REFRESH).await;
        }
    });
}

/// Atualiza a lista fora do intervalo, quando o painel abre.
pub fn refresh(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        app.state::<AppState>().friends.refresh().await;
    });
}

fn card(app: &AppHandle) -> Card {
    let accounts = app.state::<AppState>().accounts.list().unwrap_or_default();
    let active = accounts
        .accounts
        .into_iter()
        .find(|account| Some(&account.uuid) == accounts.active.as_ref());
    match active {
        Some(account) => Card {
            name: account.username,
            uuid: Some(account.uuid),
        },
        None => Card::default(),
    }
}

fn handle(app: &AppHandle, event: Event) {
    games::changed(app);
    let who = |name: String| match name.as_str() {
        "" => "Um jogador".to_owned(),
        _ => name,
    };
    let message = match event {
        Event::Changed => return,
        Event::Request(name) => format!("{} enviou um pedido de amizade", who(name)),
        Event::Accepted(name) => format!("{} aceitou o pedido de amizade", who(name)),
        Event::Opened(name) => format!("{} abriu um mundo", who(name)),
    };
    let focused = app
        .get_webview_window("main")
        .is_some_and(|window| window.is_focused().unwrap_or(false));
    if focused || overlay::is_open(app) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        // Sem serviço de notificações, o aviso fica só no launcher.
        let _ = notify_rust::Notification::new()
            .appname("Tri Launcher")
            .summary(&message)
            .show_async()
            .await;
    });
}
