//! O launcher dentro de um AppImage, com as bibliotecas que ele traz.

use std::{
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

const DESKTOP: &str = include_str!("../../assets/tri-launcher.desktop");
const ICON: &str = include_str!("../../assets/icon.svg");

/// Arquivo do AppImage em execução, se for este programa que veio nele. Um
/// terminal em AppImage, por exemplo, passa as variáveis dele adiante.
pub fn file() -> Option<PathBuf> {
    let (file, dir) = (env::var_os("APPIMAGE")?, env::var_os("APPDIR")?);
    let exe = env::current_exe().ok()?;
    exe.starts_with(dir).then(|| file.into())
}

/// Aponta o GTK e o WebKit para o que veio no AppImage.
///
/// # Safety
/// Só pode ser chamada antes de existir outra thread.
pub unsafe fn enter() {
    if file().is_none() {
        // SAFETY: garantido por quem chama.
        unsafe {
            env::remove_var("APPIMAGE");
            env::remove_var("APPDIR");
        }
        return;
    }
    let usr = PathBuf::from(env::var_os("APPDIR").unwrap_or_default()).join("usr");
    // O WebKit do pacote procura os processos dele a partir da pasta atual.
    if let Err(e) = env::set_current_dir(&usr) {
        eprintln!("não foi possível usar {}: {e}", usr.display());
    }
    for (name, path) in [
        ("GDK_PIXBUF_MODULE_FILE", "lib/loaders.cache"),
        ("GIO_EXTRA_MODULES", "lib/gio"),
        ("GST_PLUGIN_SYSTEM_PATH_1_0", "lib/gstreamer-1.0"),
        ("GSETTINGS_SCHEMA_DIR", "share/glib-2.0/schemas"),
    ] {
        // SAFETY: garantido por quem chama.
        unsafe { env::set_var(name, usr.join(path)) };
    }
    // O registro guarda caminhos, e a pasta do AppImage muda a cada abertura.
    // Um só do launcher não atrapalha o do sistema.
    let run = env::var_os("XDG_RUNTIME_DIR").map_or_else(env::temp_dir, PathBuf::from);
    // SAFETY: garantido por quem chama.
    unsafe {
        env::set_var("GST_REGISTRY_1_0", run.join("tri-launcher-gstreamer.bin"));
        env::set_var("GST_REGISTRY_FORK", "no");
    }
    warm_up(&usr.join("lib"));
}

/// Lê as bibliotecas maiores enquanto a janela é criada. Descompactar em
/// sequência, em outros núcleos, custa bem menos que aos pedaços, sob demanda.
fn warm_up(lib: &Path) {
    for name in [
        "libwebkit2gtk-4.1.so.0",
        "libjavascriptcoregtk-4.1.so.0",
        "libicudata.so.74",
        "libgtk-3.so.0",
    ] {
        let path = lib.join(name);
        std::thread::spawn(move || {
            let mut buffer = vec![0; 1 << 20];
            if let Ok(mut file) = fs::File::open(path) {
                while file.read(&mut buffer).is_ok_and(|read| read > 0) {}
            }
        });
    }
}

/// Se o AppImage está no menu de aplicativos. `None` fora de um AppImage.
pub fn in_menu() -> Option<bool> {
    let file = file()?;
    Some(data_home()?.join(ENTRY).exists() && file.exists())
}

const ICON_PATH: &str = "icons/hicolor/scalable/apps/tri-launcher.svg";
const ENTRY: &str = "applications/tri-launcher.desktop";

pub fn data_home() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| Some(env::home_dir()?.join(".local/share")))
}

/// Acrescenta o AppImage ao menu de aplicativos.
pub fn add_to_menu() -> io::Result<()> {
    let (Some(file), Some(data)) = (file(), data_home()) else {
        return Err(io::ErrorKind::NotFound.into());
    };
    write_entry(&data, &file)
}

/// Corrige o atalho do menu se o AppImage mudou de lugar.
pub fn refresh_menu() {
    if in_menu() == Some(true)
        && let Err(e) = add_to_menu()
    {
        eprintln!("não foi possível atualizar o menu de aplicativos: {e}");
    }
}

fn write_entry(data: &Path, file: &Path) -> io::Result<()> {
    let entry = data.join(ENTRY);
    let text = DESKTOP.replace(
        "Exec=tri-launcher",
        &format!("Exec={}", quote(&file.to_string_lossy())),
    );
    write(&data.join(ICON_PATH), ICON)?;
    write(&entry, &text)
}

/// Os atalhos das instâncias usam o ícone do launcher.
pub fn write_icon() -> io::Result<()> {
    match data_home() {
        Some(data) => write(&data.join(ICON_PATH), ICON),
        None => Err(io::ErrorKind::NotFound.into()),
    }
}

fn write(path: &Path, text: &str) -> io::Result<()> {
    if fs::read_to_string(path).is_ok_and(|now| now == text) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, text)
}

/// Texto no formato do campo `Exec`: aspas, e `%` dobrado.
pub fn quote(text: &str) -> String {
    let mut quoted = String::from("\"");
    for c in text.chars() {
        match c {
            // A barra é lida duas vezes: no arquivo e depois nas aspas.
            '\\' => quoted.push_str("\\\\\\\\"),
            '"' | '`' | '$' => quoted.extend(['\\', '\\', c]),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    quoted + "\""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_entry_follows_the_file() {
        let data = tempfile::tempdir().unwrap();
        let entry = || fs::read_to_string(data.path().join(ENTRY)).unwrap();
        write_entry(data.path(), Path::new("/casa/Meus Apps/tri.AppImage")).unwrap();
        assert!(entry().contains("\nExec=\"/casa/Meus Apps/tri.AppImage\"\n"));
        assert!(entry().contains("\nIcon=tri-launcher\n"));
        write_entry(data.path(), Path::new("/casa/100%$/tri.AppImage")).unwrap();
        assert!(entry().contains("\nExec=\"/casa/100%%\\\\$/tri.AppImage\"\n"));
        let icon = data
            .path()
            .join("icons/hicolor/scalable/apps/tri-launcher.svg");
        assert!(icon.exists());
    }
}
