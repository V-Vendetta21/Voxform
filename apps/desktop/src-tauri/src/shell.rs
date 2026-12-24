//! Windows, tray, global shortcuts and start-up. Holds no state of its own beyond what is needed to
//! notice changes; [`voxform_app::App`] decides everything.

use crate::commands as cmd;
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use voxform_app::{
    packs::Https,
    settings::{Overlay, OverlaySize, Settings},
    App,
};

pub struct Ctx {
    pub app: App,
    /// Last state sent to the windows.
    sent: Mutex<String>,
    shortcuts: Mutex<Registered>,
    /// The overlay as last shown, and its size.
    overlay: Mutex<Option<(Overlay, LogicalSize<f64>)>>,
    /// Where the user dragged the overlay to, until [`pump`] stores it.
    moved: Mutex<Option<(i32, i32)>>,
    autostart: Mutex<Option<bool>>,
    tray: Mutex<Option<TrayItems>>,
    /// Set while a shortcut is being recorded in the settings.
    recording: AtomicBool,
    quitting: AtomicBool,
}

#[derive(Default)]
struct Registered {
    map: Option<BTreeMap<String, String>>,
}

struct TrayItems {
    audio: CheckMenuItem<Wry>,
    bypass: CheckMenuItem<Wry>,
    mute: CheckMenuItem<Wry>,
    overlay: CheckMenuItem<Wry>,
}

pub fn run() {
    let hidden = std::env::args().any(|a| a == "--hidden");
    let app = tauri::Builder::default()
        // Must be first: a second start only brings the first one to the front.
        .plugin(tauri_plugin_single_instance::init(|h, _, _| show_main(h, None)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::Builder::new().args(["--hidden"]).build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            cmd::snapshot,
            cmd::about,
            cmd::patch,
            cmd::action,
            cmd::select,
            cmd::dismiss_notice,
            cmd::devices,
            cmd::create_route,
            cmd::remove_route,
            cmd::set_up_cable,
            cmd::verify_route,
            cmd::clear_fault,
            cmd::cards,
            cmd::preset,
            cmd::timeline,
            cmd::draft,
            cmd::save_preset,
            cmd::save_age,
            cmd::delete_preset,
            cmd::measure,
            cmd::trace,
            cmd::board,
            cmd::play_sound,
            cmd::stop_sound,
            cmd::update_sound,
            cmd::delete_sound,
            cmd::reorder_sounds,
            cmd::add_collection,
            cmd::rename_collection,
            cmd::delete_collection,
            cmd::set_shortcut,
            cmd::reset_shortcuts,
            cmd::capture_shortcut,
            cmd::news,
            cmd::check_packs,
            cmd::install_pack,
            cmd::factory_reset,
            cmd::open_control,
            cmd::import_preset,
            cmd::export_preset,
            cmd::import_pack,
            cmd::export_settings,
            cmd::import_settings,
            cmd::import_sounds,
            cmd::open_link,
            cmd::open_data_folder,
        ])
        .setup(move |a| {
            let dir = a.path().app_data_dir()?;
            a.manage(Ctx {
                app: App::new(dir, Box::new(Https)),
                sent: Default::default(),
                shortcuts: Default::default(),
                overlay: Default::default(),
                moved: Default::default(),
                autostart: Default::default(),
                tray: Default::default(),
                recording: AtomicBool::new(false),
                quitting: AtomicBool::new(false),
            });
            let h = a.handle().clone();
            // Without a tray there would be no way back to a hidden window.
            let tray = build_tray(&h).is_ok();
            let s = h.state::<Ctx>().app.settings();
            let start_hidden = tray && (hidden || s.startup.hidden) && s.onboarded;
            main_window(&h, !start_hidden)?;
            sync(&h);
            std::thread::Builder::new().name("voxform-ui".into()).spawn(move || pump(h))?;
            Ok(())
        })
        .on_window_event(|w, e| {
            let h = w.app_handle();
            let c = h.state::<Ctx>();
            match (w.label(), e) {
                ("main", WindowEvent::CloseRequested { api, .. }) if !c.quitting.load(Relaxed) => {
                    if c.app.settings().startup.close_to_tray && c.tray.lock().unwrap().is_some() {
                        api.prevent_close();
                        let _ = w.hide();
                    } else {
                        quit(h);
                    }
                }
                // Only noted here: this runs on the main thread, which must not wait for a lock that
                // another thread holds while it talks to a window.
                ("overlay", WindowEvent::Moved(p)) => *c.moved.lock().unwrap() = Some((p.x, p.y)),
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("Voxform could not start");
    app.run(|h, e| {
        // Also sent when the user logs out or shuts the computer down.
        if let tauri::RunEvent::Exit = e {
            h.state::<Ctx>().app.close();
        }
    });
}

fn main_window(h: &AppHandle, visible: bool) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(h, "main", WebviewUrl::App("index.html".into()))
        .title("Voxform")
        .inner_size(1060.0, 720.0)
        .min_inner_size(780.0, 560.0)
        // Small laptop screens: the taskbar must not cover the lower edge.
        .prevent_overflow()
        .center()
        .background_color(tauri::window::Color(12, 13, 16, 255))
        .visible(visible)
        .build()
}

pub fn show_main(h: &AppHandle, page: Option<&str>) {
    let w = h.get_webview_window("main").or_else(|| main_window(h, true).ok());
    if let Some(w) = w {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        if let Some(p) = page {
            let _ = w.emit("page", p);
        }
    }
}

fn quit(h: &AppHandle) {
    let c = h.state::<Ctx>();
    c.quitting.store(true, Relaxed);
    c.app.flush();
    h.exit(0);
}

fn build_tray(h: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(h, "open", "Open Voxform", true, None::<&str>)?;
    let check = |id: &str, label: &str| CheckMenuItem::with_id(h, id, label, true, false, None::<&str>);
    let items = TrayItems {
        audio: check("audio", "Voice changer on")?,
        bypass: check("bypass", "Bypass")?,
        mute: check("mute", "Mute output")?,
        overlay: check("overlay", "Show overlay")?,
    };
    let exit = MenuItem::with_id(h, "quit", "Quit Voxform", true, None::<&str>)?;
    let line = PredefinedMenuItem::separator(h)?;
    let menu = Menu::with_items(h, &[&open, &line, &items.audio, &items.bypass, &items.mute, &items.overlay, &line, &exit])?;
    TrayIconBuilder::with_id("tray")
        .icon(h.default_window_icon().cloned().ok_or(tauri::Error::InvalidIcon(std::io::Error::other("no icon")))?)
        .tooltip("Voxform")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|h, e| match e.id().as_ref() {
            "open" => show_main(h, None),
            "quit" => quit(h),
            "audio" => {
                let c = h.state::<Ctx>();
                let on = c.app.settings().audio.running;
                let _ = c.app.patch(serde_json::json!({ "audio": { "running": !on } }));
                background(h);
            }
            id => run_action(h, id),
        })
        .on_tray_icon_event(|t, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_main(t.app_handle(), None);
            }
        })
        .build(h)?;
    *h.state::<Ctx>().tray.lock().unwrap() = Some(items);
    Ok(())
}

fn background(h: &AppHandle) {
    let h = h.clone();
    std::thread::spawn(move || sync(&h));
}

/// Runs an action from the tray or a shortcut. Errors go to the control window if it is open.
fn run_action(h: &AppHandle, name: &str) {
    let (h, name) = (h.clone(), name.to_string());
    std::thread::spawn(move || {
        if let Err(e) = h.state::<Ctx>().app.action(&name) {
            let _ = h.emit("problem", e);
        }
        sync(&h);
    });
}

pub fn pause_shortcuts(h: &AppHandle, active: bool) {
    h.state::<Ctx>().recording.store(active, Relaxed);
}

/// Brings windows, tray, shortcuts and autostart in line with the app state. Call from any thread
/// except the main one.
pub fn sync(h: &AppHandle) {
    let c = h.state::<Ctx>();
    let s = c.app.settings();
    register(h, &c, &s);
    overlay(h, &c, &s);
    if let Some(t) = &*c.tray.lock().unwrap() {
        let _ = t.audio.set_checked(s.audio.running);
        let _ = t.bypass.set_checked(s.audio.bypass);
        let _ = t.mute.set_checked(s.audio.muted);
        let _ = t.overlay.set_checked(s.overlay.enabled && s.overlay.visible);
    }
    let mut auto = c.autostart.lock().unwrap();
    // At start only read; the entry is written when the user changes the setting.
    let before = auto.replace(s.startup.with_system);
    if before.is_some_and(|b| b != s.startup.with_system) {
        let m = h.autolaunch();
        let r = if s.startup.with_system { m.enable() } else { m.disable() };
        if let Err(e) = r {
            let _ = h.emit("problem", format!("The start-up entry could not be changed: {e}"));
        }
    }
    drop(auto);
    if let Ok(now) = serde_json::to_string(&c.app.snapshot()) {
        let mut sent = c.sent.lock().unwrap();
        if *sent != now {
            let _ = h.emit("state", serde_json::from_str::<serde_json::Value>(&now).unwrap_or_default());
            *sent = now;
        }
    }
}

fn register(h: &AppHandle, c: &Ctx, s: &Settings) {
    let want = if s.hotkeys.enabled { s.hotkeys.map.clone() } else { BTreeMap::new() };
    let mut reg = c.shortcuts.lock().unwrap();
    if reg.map.as_ref() == Some(&want) {
        return;
    }
    let g = h.global_shortcut();
    let _ = g.unregister_all();
    let mut errors = BTreeMap::new();
    for (action, combo) in &want {
        let name = action.clone();
        let r = g.on_shortcut(combo.as_str(), move |h, _, e| {
            if e.state == ShortcutState::Pressed && !h.state::<Ctx>().recording.load(Relaxed) {
                run_action(h, &name);
            }
        });
        if r.is_err() {
            errors.insert(action.clone(), format!("{combo} is not available. Another application or the system uses it."));
        }
    }
    c.app.set_shortcut_errors(errors);
    reg.map = Some(want);
}

/// Logical size of the overlay window. The numbers follow overlay.css.
fn overlay_size(o: &Overlay, pins: usize) -> LogicalSize<f64> {
    let k = match o.size {
        OverlaySize::Small => 0.85,
        OverlaySize::Medium => 1.0,
        OverlaySize::Large => 1.25,
    };
    // One button more than there are pins, for the plain voice, in two columns.
    let rows = (pins + 2) / 2;
    let hh = if o.expanded { 170.0 + 34.0 * rows as f64 } else { 52.0 };
    LogicalSize::new(348.0 * k, hh * k)
}

fn overlay(h: &AppHandle, c: &Ctx, s: &Settings) {
    let mut last = c.overlay.lock().unwrap();
    let want = &s.overlay;
    let window = h.get_webview_window("overlay");
    let size = overlay_size(want, s.pins.len());
    if last.as_ref().is_some_and(|l| l.0 == *want && l.1 == size) && window.is_some() == want.enabled {
        return;
    }
    if !want.enabled {
        // Destroyed, not hidden: a disabled overlay costs nothing.
        if let Some(w) = window {
            let _ = w.destroy();
        }
        *last = Some((want.clone(), size));
        return;
    }
    let (w, fresh) = match window {
        Some(w) => (w, false),
        None => {
            let b = WebviewWindowBuilder::new(h, "overlay", WebviewUrl::App("overlay.html".into()))
                .title("Voxform overlay")
                .inner_size(size.width, size.height)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                // GTK gives a window that cannot be resized the natural height of its web view.
                .resizable(cfg!(target_os = "linux"))
                .always_on_top(true)
                .visible_on_all_workspaces(true)
                .skip_taskbar(true)
                // Clicking it must not take the keyboard away from a game or a chat.
                .focused(false)
                .focusable(false)
                .visible(false);
            match b.build() {
                Ok(w) => (w, true),
                Err(e) => {
                    let _ = h.emit("problem", format!("The overlay could not be opened: {e}"));
                    return;
                }
            }
        }
    };
    let resized = fresh || last.as_ref().is_none_or(|l| l.1 != size);
    if resized {
        let _ = w.set_min_size(Some(size));
        let _ = w.set_max_size(Some(size));
        let _ = w.set_size(size);
    }
    let mut stored = want.clone();
    if fresh || resized {
        let p = place(&w, want.position, size);
        let _ = w.set_position(p);
        stored.position = want.position.map(|_| (p.x, p.y));
    } else if last.as_ref().is_some_and(|l| l.0.position != want.position) && want.position.is_none() {
        let _ = w.set_position(place(&w, None, size));
    }
    let _ = w.set_ignore_cursor_events(want.click_through);
    if want.visible {
        let _ = w.show();
        let _ = w.set_always_on_top(true);
    } else {
        let _ = w.hide();
    }
    *last = Some((stored, size));
}

/// Keeps the overlay completely on a connected screen, also after a monitor was removed.
fn place(w: &WebviewWindow, want: Option<(i32, i32)>, size: LogicalSize<f64>) -> PhysicalPosition<i32> {
    let monitors = w.available_monitors().unwrap_or_default();
    let inside = |p: (i32, i32)| {
        monitors.iter().find(|m| {
            let (o, s) = (m.position(), m.size());
            p.0 + 40 >= o.x && p.0 < o.x + s.width as i32 && p.1 + 10 >= o.y && p.1 < o.y + s.height as i32
        })
    };
    let main = || w.primary_monitor().ok().flatten().or_else(|| monitors.first().cloned());
    let Some(m) = want.and_then(inside).cloned().or_else(main) else { return PhysicalPosition::new(40, 40) };
    let s = size.to_physical::<i32>(m.scale_factor());
    let (o, d) = (m.position(), m.size());
    let (mw, mh) = (d.width as i32, d.height as i32);
    let p = want.filter(|p| inside(*p).is_some()).unwrap_or((o.x + (mw - s.width) / 2, o.y + 12));
    PhysicalPosition::new(p.0.clamp(o.x, (o.x + mw - s.width).max(o.x)), p.1.clamp(o.y, (o.y + mh - s.height).max(o.y)))
}

/// Stores a dragged overlay position. Our own placement is reported as a move too, but only to the
/// position already known.
fn keep_position(c: &Ctx) {
    let Some(p) = c.moved.lock().unwrap().take() else { return };
    let mut o = c.overlay.lock().unwrap();
    if let Some((o, _)) = o.as_mut().filter(|o| o.0.enabled && o.0.visible && o.0.position != Some(p)) {
        let first = o.position.is_none();
        o.position = Some(p);
        // Without a stored position the first report is the default placement, not a drag.
        if !first {
            let _ = c.app.patch(serde_json::json!({ "overlay": { "position": [p.0, p.1] } }));
        }
    }
}

/// Sends meters to visible windows and watches for changes the audio engine makes by itself.
fn pump(h: AppHandle) {
    let c = h.state::<Ctx>();
    let mut slow = Instant::now();
    let mut check = Instant::now() + Duration::from_secs(20);
    loop {
        let quiet = c.app.settings().look.quiet;
        std::thread::sleep(Duration::from_millis(if quiet { 120 } else { 40 }));
        if c.quitting.load(Relaxed) {
            return;
        }
        let seen: Vec<WebviewWindow> =
            h.webview_windows().into_values().filter(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false)).collect();
        if seen.is_empty() {
            // Nobody is looking: no meters, no webview work.
            std::thread::sleep(Duration::from_millis(200));
        } else {
            let m = c.app.meters();
            for w in seen {
                let _ = h.emit_to(w.label(), "meters", &m);
            }
        }
        if slow.elapsed() > Duration::from_millis(250) {
            slow = Instant::now();
            keep_position(&c);
            if c.app.tick() {
                sync(&h);
            }
        }
        if Instant::now() > check {
            check = Instant::now() + Duration::from_secs(1800);
            if c.app.wants_automatic_check() {
                let h = h.clone();
                std::thread::spawn(move || {
                    if let Ok(n) = h.state::<Ctx>().app.check_packs() {
                        let _ = h.emit("news", n);
                    }
                });
            }
        }
    }
}
