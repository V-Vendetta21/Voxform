//! What the interface can ask for. All commands are `async` so that Tauri runs them off the main
//! thread: device calls and file dialogs may block.

use crate::shell::{self, Ctx};
use serde_json::Value;
use std::path::PathBuf;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use voxform_app::{
    app::{About, Board, News, Snapshot, Timeline},
    library::Card,
    soundboard::Sound,
    Res,
};
use voxform_audio::{dsp, sounds, DeviceList, Verification};

type S<'a> = State<'a, Ctx>;

macro_rules! commands {
    ($($(#[$m:meta])* $name:ident($c:ident $(, $a:ident: $t:ty)*) -> $r:ty $b:block)*) => {
        $($(#[$m])* #[tauri::command]
        pub async fn $name(h: AppHandle, $c: S<'_> $(, $a: $t)*) -> Res<$r> {
            let r: Res<$r> = $b;
            shell::sync(&h);
            r
        })*
    };
}

commands! {
    snapshot(c) -> Snapshot { Ok(c.app.snapshot()) }
    about(c) -> About { Ok(c.app.about()) }
    patch(c, patch: Value) -> () { c.app.patch(patch) }
    action(c, name: String) -> () { c.app.action(&name) }
    select(c, id: String) -> () { c.app.select(&id) }
    dismiss_notice(c) -> () { c.app.dismiss_notice(); Ok(()) }

    devices(c) -> DeviceList { Ok(c.app.devices()) }
    create_route(c) -> () { c.app.create_route() }
    remove_route(c) -> () { c.app.remove_route() }
    set_up_cable(c) -> bool { c.app.set_up_cable() }
    verify_route(c) -> Verification { Ok(c.app.verify_route()) }
    clear_fault(c) -> () { c.app.engine().clear_fault(); Ok(()) }

    cards(c) -> Vec<Card> { Ok(c.app.cards()) }
    preset(c, id: String) -> dsp::Preset { c.app.preset(&id) }
    timeline(c, id: String) -> Timeline { c.app.timeline(&id) }
    draft(c, preset: Option<Value>) -> Vec<dsp::preset::Issue> { Ok(c.app.draft(preset)) }
    save_preset(c, preset: Value, select: bool) -> String { c.app.save_preset(preset, select) }
    save_age(c, name: String) -> String { c.app.save_age(&name) }
    delete_preset(c, id: String) -> () { c.app.delete_preset(&id) }
    measure(c, preset: Value) -> dsp::trace::Cost { c.app.measure(preset) }
    trace(c, preset: Value) -> Vec<i8> { c.app.trace(preset) }

    board(c) -> Board { Ok(c.app.board()) }
    play_sound(c, id: u32) -> () { c.app.play_sound(id) }
    stop_sound(c, id: u32) -> () { c.app.engine().stop_sound(id); Ok(()) }
    update_sound(c, sound: Sound) -> () { c.app.with_sounds(|s| s.update(sound)) }
    delete_sound(c, id: u32) -> () { c.app.delete_sound(id) }
    reorder_sounds(c, ids: Vec<u32>) -> () { c.app.with_sounds(|s| s.reorder(&ids)) }
    add_collection(c, name: String) -> u32 { c.app.with_sounds(|s| s.add_collection(&name)) }
    rename_collection(c, id: u32, name: String) -> () { c.app.with_sounds(|s| s.rename_collection(id, &name)) }
    delete_collection(c, id: u32) -> () { c.app.with_sounds(|s| s.delete_collection(id)) }

    set_shortcut(c, action: String, combo: Option<String>) -> Option<String> { c.app.set_shortcut(&action, combo.as_deref()) }
    reset_shortcuts(c) -> () { c.app.reset_shortcuts(); Ok(()) }

    news(c) -> News { Ok(c.app.news()) }
    check_packs(c) -> News { c.app.check_packs() }
    install_pack(c, id: String) -> usize { c.app.install_pack(&id) }

    factory_reset(c, presets: bool, sounds: bool) -> () { c.app.factory_reset(presets, sounds) }
}

/// Recording a shortcut must not trigger the one being pressed.
#[tauri::command]
pub async fn capture_shortcut(h: AppHandle, active: bool) {
    shell::pause_shortcuts(&h, active);
}

#[tauri::command]
pub async fn open_control(h: AppHandle, page: Option<String>) {
    shell::show_main(&h, page.as_deref());
}

fn pick(h: &AppHandle, title: &str, name: &str, ext: &[&str]) -> Option<PathBuf> {
    h.dialog().file().set_title(title).add_filter(name, ext).blocking_pick_file().and_then(|f| f.into_path().ok())
}

fn place(h: &AppHandle, title: &str, file: &str) -> Option<PathBuf> {
    h.dialog()
        .file()
        .set_title(title)
        .set_file_name(file)
        .add_filter("JSON", &["json"])
        .blocking_save_file()
        .and_then(|f| f.into_path().ok())
}

/// File commands return `None` when the dialog was cancelled.
#[tauri::command]
pub async fn import_preset(h: AppHandle, c: S<'_>) -> Res<Option<String>> {
    let r = pick(&h, "Import a voice or soundspace", "Voxform preset", &["json"]).map(|p| c.app.import_preset(&p)).transpose();
    shell::sync(&h);
    r
}

#[tauri::command]
pub async fn export_preset(h: AppHandle, c: S<'_>, id: String) -> Res<bool> {
    let file = format!("{}.json", id.rsplit('.').next().unwrap_or("preset"));
    place(&h, "Export preset", &file).map(|p| c.app.export_preset(&id, &p)).transpose().map(|r| r.is_some())
}

#[tauri::command]
pub async fn import_pack(h: AppHandle, c: S<'_>) -> Res<Option<usize>> {
    let r = pick(&h, "Import a voice pack", "Voxform pack", &["json"]).map(|p| c.app.import_pack(&p)).transpose();
    shell::sync(&h);
    r
}

#[tauri::command]
pub async fn export_settings(h: AppHandle, c: S<'_>) -> Res<bool> {
    place(&h, "Save a backup", "voxform-backup.json").map(|p| c.app.export_settings(&p)).transpose().map(|r| r.is_some())
}

#[tauri::command]
pub async fn import_settings(h: AppHandle, c: S<'_>) -> Res<Option<usize>> {
    let r = pick(&h, "Restore a backup", "Voxform backup", &["json"]).map(|p| c.app.import_settings(&p)).transpose();
    shell::sync(&h);
    r
}

/// Adds the chosen files. Files that cannot be used are reported one by one; the others are kept.
#[tauri::command]
pub async fn import_sounds(h: AppHandle, c: S<'_>, collection: Option<u32>) -> Res<Vec<String>> {
    let files = h.dialog().file().set_title("Add sounds").add_filter("Audio", sounds::EXTENSIONS).blocking_pick_files().unwrap_or_default();
    let errors = files
        .into_iter()
        .filter_map(|f| f.into_path().ok())
        .filter_map(|p| c.app.with_sounds(|s| s.import(&p, collection)).err())
        .collect();
    shell::sync(&h);
    Ok(errors)
}

/// Opens a web page in the browser. Only pages Voxform itself links to.
#[tauri::command]
pub async fn open_link(h: AppHandle, url: String) -> Res {
    const ALLOWED: &[&str] = &[
        "https://github.com/V-Vendetta21/Voxform",
        "https://vb-audio.com/",
        "https://www.vb-cable.com/",
        "https://existential.audio/blackhole/",
    ];
    if !ALLOWED.iter().any(|a| url.starts_with(a)) {
        return Err("This link is not on Voxform's list.".into());
    }
    h.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn open_data_folder(h: AppHandle, c: S<'_>) -> Res {
    h.opener().open_path(c.app.about().data_dir, None::<&str>).map_err(|e| e.to_string())
}
