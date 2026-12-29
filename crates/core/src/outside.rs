//! Programas de fora do launcher: Java, Bedrock e navegador.

use std::{env, ffi::OsStr, process::Command};

/// O que vale só para o launcher: ajustes da webview e as bibliotecas que o
/// AppImage traz. Outro programa usaria versões trocadas delas.
const OURS: [&str; 12] = [
    "WEBKIT_DISABLE_DMABUF_RENDERER",
    "JSC_useJIT",
    "GDK_PIXBUF_MODULE_FILE",
    "GIO_EXTRA_MODULES",
    "GSETTINGS_SCHEMA_DIR",
    "GST_PLUGIN_SYSTEM_PATH_1_0",
    "GST_REGISTRY_1_0",
    "GST_REGISTRY_FORK",
    "APPIMAGE",
    "APPDIR",
    "ARGV0",
    "OWD",
];

/// Um comando com o ambiente que o sistema daria a ele.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    if env::var_os("APPDIR").is_some() {
        // A pasta atual é a do AppImage, que some quando o launcher fecha.
        command.current_dir(env::home_dir().unwrap_or_else(|| "/".into()));
    }
    for name in OURS {
        command.env_remove(name);
    }
    command
}
