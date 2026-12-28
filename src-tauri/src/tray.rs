//! Ícone na bandeja enquanto um jogo está aberto e a janela não existe.

use ksni::{
    Icon, Tray, TrayMethods,
    menu::{MenuItem, StandardItem},
};
use tauri::{AppHandle, Manager};

use crate::{AppState, window};

pub struct GameTray {
    app: AppHandle,
    id: String,
    name: String,
}

impl Tray for GameTray {
    fn id(&self) -> String {
        "tru-launcher".into()
    }

    fn title(&self) -> String {
        format!("Tru Launcher: {}", self.name)
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        let Some(icon) = self.app.default_window_icon() else {
            return Vec::new();
        };
        let mut data = icon.rgba().to_vec();
        // O protocolo da bandeja usa ARGB.
        for pixel in data.as_chunks_mut::<4>().0 {
            pixel.rotate_right(1);
        }
        vec![Icon {
            width: icon.width() as i32,
            height: icon.height() as i32,
            data,
        }]
    }

    fn activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        open(&self.app);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem {
                label: "Abrir o Tru Launcher".into(),
                activate: Box::new(|tray: &mut Self, _| open(&tray.app)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: format!("Fechar {}", self.name),
                activate: Box::new(|tray: &mut Self, _| {
                    tray.app.state::<AppState>().games.stop(&tray.id);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

fn open(app: &AppHandle) {
    let handle = app.clone();
    // A janela só pode ser criada na thread principal.
    let _ = app.run_on_main_thread(move || {
        let _ = window::show(&handle);
    });
}

/// Sem bandeja no sistema (GNOME puro, por exemplo), devolve `None`: a janela
/// volta quando o jogo fecha, ou ao abrir o launcher de novo.
pub async fn show(app: &AppHandle, id: &str, name: &str) -> Option<ksni::Handle<GameTray>> {
    let tray = GameTray {
        app: app.clone(),
        id: id.to_owned(),
        name: name.to_owned(),
    };
    tray.spawn().await.ok()
}
