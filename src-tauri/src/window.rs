use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, window::Color};

use crate::AppState;

/// Mostra a janela, criando-a se ela tiver sido destruída.
pub fn show(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("main") {
        window.show()?;
        return window.set_focus();
    }
    let theme = app.state::<AppState>().settings.lock().unwrap().theme;
    // O tema entra antes do primeiro quadro para a janela não piscar.
    // A moldura e as paisagens são escuras nos dois temas.
    let background = Color(7, 9, 12, 255);
    WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("Tri Launcher")
        .inner_size(1080.0, 700.0)
        .min_inner_size(480.0, 360.0)
        .decorations(false)
        .background_color(background)
        .initialization_script(format!(
            "document.documentElement.dataset.theme = '{}';",
            theme.as_str()
        ))
        .build()?;
    Ok(())
}

/// Destrói a janela em vez de escondê-la: a webview é quase toda a RAM do
/// launcher, e durante o jogo ela não serve para nada.
pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.destroy();
    }
}
