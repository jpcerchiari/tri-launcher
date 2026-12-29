//! Painel sobre o jogo, aberto por um atalho do compositor.
//!
//! Usa o protocolo layer-shell do Wayland, que existe no Hyprland, no Sway e
//! no KDE, mas não no GNOME. A biblioteca é carregada só aqui, para o launcher
//! abrir também em sistemas sem ela.

use std::{
    ffi::{CStr, c_char, c_int},
    sync::OnceLock,
};

use gtk::{
    ffi::GtkWindow,
    glib::translate::ToGlibPtr,
    prelude::{GtkWindowExt, WidgetExt},
};
use libloading::Library;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, window::Color};

use crate::{appimage, window};

/// Argumento com que o atalho chama o launcher.
pub const ARGUMENT: &str = "--overlay";
pub const LABEL: &str = "overlay";

/// Bordas da tela, na ordem do gtk-layer-shell.
const RIGHT: c_int = 1;
const TOP: c_int = 2;
const LAYER_OVERLAY: c_int = 3;
const KEYBOARD_EXCLUSIVE: c_int = 1;
const EDGES: c_int = 4;
const NAMESPACE: &CStr = c"tri-launcher";

struct LayerShell {
    init: unsafe extern "C" fn(*mut GtkWindow),
    set_layer: unsafe extern "C" fn(*mut GtkWindow, c_int),
    set_keyboard: unsafe extern "C" fn(*mut GtkWindow, c_int),
    set_anchor: unsafe extern "C" fn(*mut GtkWindow, c_int, c_int),
    set_margin: unsafe extern "C" fn(*mut GtkWindow, c_int, c_int),
    set_zone: unsafe extern "C" fn(*mut GtkWindow, c_int),
    set_namespace: unsafe extern "C" fn(*mut GtkWindow, *const c_char),
}

/// `None` se o sistema não tem a biblioteca ou o compositor não a atende.
/// Só pode ser chamada na thread principal, com o GTK iniciado.
fn layer_shell() -> Option<&'static LayerShell> {
    static SHELL: OnceLock<Option<LayerShell>> = OnceLock::new();
    SHELL
        .get_or_init(|| {
            // SAFETY: as assinaturas são as do gtk-layer-shell.h, e a
            // biblioteca nunca é descarregada.
            unsafe {
                let library = Library::new("libgtk-layer-shell.so.0").ok()?;
                let library: &'static Library = Box::leak(Box::new(library));
                let supported = library
                    .get::<unsafe extern "C" fn() -> c_int>(c"gtk_layer_is_supported")
                    .ok()?;
                if supported() == 0 {
                    return None;
                }
                Some(LayerShell {
                    init: *library.get(c"gtk_layer_init_for_window").ok()?,
                    set_layer: *library.get(c"gtk_layer_set_layer").ok()?,
                    set_keyboard: *library.get(c"gtk_layer_set_keyboard_mode").ok()?,
                    set_anchor: *library.get(c"gtk_layer_set_anchor").ok()?,
                    set_margin: *library.get(c"gtk_layer_set_margin").ok()?,
                    set_zone: *library.get(c"gtk_layer_set_exclusive_zone").ok()?,
                    set_namespace: *library.get(c"gtk_layer_set_namespace").ok()?,
                })
            }
        })
        .as_ref()
}

/// Comando para o atalho, se o painel funciona neste sistema. A primeira
/// chamada é na inicialização: a consulta exige a thread principal, e o caminho
/// do programa muda depois de uma atualização.
pub fn command() -> Option<String> {
    static COMMAND: OnceLock<Option<String>> = OnceLock::new();
    COMMAND
        .get_or_init(|| {
            layer_shell()?;
            let program = appimage::file().or_else(|| std::env::current_exe().ok())?;
            let program = program.display().to_string();
            // O compositor passa a linha a um shell.
            let plain = |c: char| c.is_alphanumeric() || "/._-+".contains(c);
            Some(if program.chars().all(plain) {
                format!("{program} {ARGUMENT}")
            } else {
                format!("'{}' {ARGUMENT}", program.replace('\'', r"'\''"))
            })
        })
        .clone()
}

pub fn is_open(app: &AppHandle) -> bool {
    app.get_webview_window(LABEL).is_some()
}

/// Abre o painel, ou o fecha se já estiver aberto.
pub fn toggle(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if is_open(&handle) {
            close(&handle);
        } else if let Err(e) = open(&handle) {
            eprintln!("não foi possível abrir o painel: {e}");
        }
    });
}

/// Destrói o painel, para devolver a memória ao jogo.
pub fn close(app: &AppHandle) {
    if let Some(panel) = app.get_webview_window(LABEL) {
        let _ = panel.destroy();
    }
}

/// Prende a janela ao canto superior direito, por cima do jogo e sem receber o
/// teclado. Devolve `false` se o sistema não permite.
pub fn pin(window: &gtk::Window, margin: i32) -> bool {
    let Some(shell) = layer_shell() else {
        return false;
    };
    let raw: *mut GtkWindow = window.to_glib_none().0;
    // SAFETY: a janela existe e estamos na thread principal.
    unsafe {
        (shell.init)(raw);
        (shell.set_namespace)(raw, NAMESPACE.as_ptr());
        (shell.set_layer)(raw, LAYER_OVERLAY);
        for edge in [RIGHT, TOP] {
            (shell.set_anchor)(raw, edge, 1);
            (shell.set_margin)(raw, edge, margin);
        }
    }
    true
}

fn open(app: &AppHandle) -> tauri::Result<()> {
    // Sem o protocolo, uma janela comum ficaria atrás do jogo.
    let Some(shell) = layer_shell() else {
        return window::show(app);
    };
    let panel = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html?overlay".into()))
        .title("Tri Launcher")
        .decorations(false)
        .transparent(true)
        .background_color(Color(0, 0, 0, 0))
        .visible(false)
        .build()?;
    let gtk = panel.gtk_window()?;
    // O papel da janela só pode ser definido antes de ela existir na tela.
    gtk.unrealize();
    gtk.set_resizable(true);
    let raw: *mut GtkWindow = {
        let window: &gtk::Window = gtk.as_ref();
        window.to_glib_none().0
    };
    // SAFETY: a janela existe e estamos na thread principal.
    unsafe {
        (shell.init)(raw);
        (shell.set_namespace)(raw, NAMESPACE.as_ptr());
        (shell.set_layer)(raw, LAYER_OVERLAY);
        (shell.set_keyboard)(raw, KEYBOARD_EXCLUSIVE);
        // Cobre também as barras do sistema.
        (shell.set_zone)(raw, -1);
        for edge in 0..EDGES {
            (shell.set_anchor)(raw, edge, 1);
        }
    }
    gtk.show_all();
    Ok(())
}
