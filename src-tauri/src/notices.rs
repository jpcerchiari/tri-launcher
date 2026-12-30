//! Avisos: por cima do jogo quando há um aberto, ou pelo sistema.
//!
//! Por cima do jogo, são uma janela nativa pequena. Uma webview gastaria a
//! memória que o launcher devolve ao jogo.

use std::{cell::RefCell, f64::consts::FRAC_PI_6, sync::Once, time::Duration};

use gtk::{cairo, glib, pango, prelude::*};
use tauri::{AppHandle, Manager};

use crate::{AppState, overlay};

const LIFETIME: Duration = Duration::from_secs(6);
const FADE: u32 = 220;
const MAX_CARDS: usize = 3;
const MARGIN: i32 = 24;
const WIDTH: i32 = 340;
const STYLE: &[u8] = b"
.tri-notices { background: transparent; }
.tri-card {
  background-color: rgba(11, 14, 19, 0.96);
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-left: 4px solid #3fe5c3;
  border-radius: 12px;
  padding: 14px 18px 14px 14px;
}
.tri-title { color: #ffffff; font-size: 15px; font-weight: 800; }
.tri-detail { color: rgba(255, 255, 255, 0.72); font-size: 13px; }
";

thread_local! {
    /// Janela com os cartões à vista. Só existe enquanto há algum.
    static STACK: RefCell<Option<(gtk::Window, gtk::Box)>> = const { RefCell::new(None) };
}

/// Mostra um aviso, a não ser que a pessoa já esteja vendo o launcher.
pub fn show(app: &AppHandle, title: String, detail: impl Into<String>) {
    let detail = detail.into();
    let focused = app
        .get_webview_window("main")
        .is_some_and(|window| window.is_focused().unwrap_or(false));
    if focused || overlay::is_open(app) {
        return;
    }
    let state = app.state::<AppState>();
    if state.games.any_running() {
        if state.settings.lock().unwrap().hide_notices {
            return;
        }
        if overlay::command().is_some() {
            let _ = app.run_on_main_thread(move || push(&title, &detail));
            return;
        }
    }
    tauri::async_runtime::spawn(async move {
        // Sem serviço de notificações, o aviso fica só no launcher.
        let _ = notify_rust::Notification::new()
            .appname("Tri Launcher")
            .summary(&title)
            .body(&detail)
            .show_async()
            .await;
    });
}

/// Aviso que só interessa a quem está jogando.
pub fn show_in_game(app: &AppHandle, title: String, detail: impl Into<String>) {
    if app.state::<AppState>().games.any_running() {
        show(app, title, detail);
    }
}

fn push(title: &str, detail: &str) {
    let Some(stack) = stack() else { return };
    let cards = stack.children();
    if cards.len() >= MAX_CARDS {
        stack.remove(&cards[0]);
    }
    let card = card(title, detail);
    stack.add(&card);
    card.show_all();
    card.set_reveal_child(true);
    glib::timeout_add_local_once(LIFETIME, move || {
        card.set_reveal_child(false);
        glib::timeout_add_local_once(Duration::from_millis(FADE.into()), move || {
            stack.remove(&card);
            if stack.children().is_empty() {
                close(&stack);
            }
        });
    });
}

/// Fecha a janela dos cartões, se ela ainda for a atual.
fn close(stack: &gtk::Box) {
    STACK.with_borrow_mut(|current| {
        if let Some((window, _)) = current.take_if(|(_, cards)| cards == stack) {
            // SAFETY: nada mais guarda a janela, e os cartões já saíram.
            unsafe { window.destroy() };
        }
    });
}

fn stack() -> Option<gtk::Box> {
    if let Some(cards) = STACK.with_borrow(|now| now.as_ref().map(|(_, cards)| cards.clone())) {
        return Some(cards);
    }
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    let screen = WidgetExt::screen(&window)?;
    window.set_visual(screen.rgba_visual().as_ref());
    window.set_app_paintable(true);
    window.set_decorated(false);
    window.style_context().add_class("tri-notices");
    static STYLED: Once = Once::new();
    STYLED.call_once(|| {
        let style = gtk::CssProvider::new();
        if style.load_from_data(STYLE).is_ok() {
            let priority = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION;
            gtk::StyleContext::add_provider_for_screen(&screen, &style, priority);
        }
    });
    if !overlay::pin(&window, MARGIN) {
        return None;
    }
    // Sem área de entrada, os cliques passam direto para o jogo. O GTK a refaz
    // a cada mudança de tamanho.
    window.connect_size_allocate(|window, _| {
        if let Some(surface) = window.window() {
            surface.input_shape_combine_region(&cairo::Region::create(), 0, 0);
        }
    });
    let cards = gtk::Box::new(gtk::Orientation::Vertical, 10);
    cards.set_size_request(WIDTH, -1);
    window.add(&cards);
    window.show_all();
    STACK.set(Some((window, cards.clone())));
    Some(cards)
}

fn card(title: &str, detail: &str) -> gtk::Revealer {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    row.style_context().add_class("tri-card");
    let logo = gtk::DrawingArea::new();
    logo.set_size_request(34, 38);
    logo.set_valign(gtk::Align::Center);
    logo.connect_draw(|area, context| {
        let size = f64::from(area.allocated_height()) / 2.0;
        let _ = cube(context, f64::from(area.allocated_width()) / 2.0, size);
        glib::Propagation::Stop
    });
    row.add(&logo);
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 3);
    texts.set_valign(gtk::Align::Center);
    for (text, class) in [(title, "tri-title"), (detail, "tri-detail")] {
        let label = gtk::Label::new(Some(text));
        label.style_context().add_class(class);
        label.set_xalign(0.0);
        // O nome vem de outra pessoa e pode ser longo.
        label.set_ellipsize(pango::EllipsizeMode::End);
        label.set_max_width_chars(34);
        texts.add(&label);
    }
    row.pack_start(&texts, true, true, 0);
    let revealer = gtk::Revealer::new();
    // Quem desliga as animações do sistema também não as vê aqui.
    revealer.set_transition_type(gtk::RevealerTransitionType::Crossfade);
    revealer.set_transition_duration(FADE);
    revealer.add(&row);
    revealer
}

/// A marca do launcher: um cubo visto de cima, uma cor por face.
fn cube(context: &cairo::Context, center: f64, size: f64) -> Result<(), cairo::Error> {
    let corner = |step: f64| {
        let angle = FRAC_PI_6 * (2.0 * step - 3.0);
        (center + size * angle.cos(), size + size * angle.sin())
    };
    for (first, (red, green, blue)) in [
        (5.0, (0.45, 0.96, 0.85)),
        (1.0, (0.25, 0.90, 0.76)),
        (3.0, (0.13, 0.62, 0.53)),
    ] {
        context.move_to(center, size);
        for step in [first, first + 1.0, first + 2.0] {
            let (x, y) = corner(step);
            context.line_to(x, y);
        }
        context.close_path();
        context.set_source_rgb(red, green, blue);
        context.fill()?;
    }
    Ok(())
}
