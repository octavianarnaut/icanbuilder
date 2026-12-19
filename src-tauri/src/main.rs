#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Tauri shell. Editing and files live in `icon_core::store::Workspace`: every
//! file is saved after every change in the app's files folder, and the last
//! one reopens on launch. This file adds the native dialogs (exports, reveal).

use icon_core::store::Workspace;
use serde_json::Value;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

struct AppState(Mutex<Workspace>);

/// Editing and file commands.
#[tauri::command]
fn call(cmd: String, args: Value, state: State<AppState>) -> Result<Value, String> {
    state.0.lock().unwrap().call(&cmd, &args)
}

/// Writes every canvas as `<name>.svg` into a folder the user picks.
#[tauri::command]
async fn export_all(app: AppHandle, state: State<'_, AppState>) -> Result<Option<String>, String> {
    let Some(dir) = app.dialog().file().blocking_pick_folder() else { return Ok(None) };
    let dir = dir.into_path().map_err(|e| e.to_string())?;
    let ws = state.0.lock().unwrap();
    let canvases: Vec<_> = ws.app.project.view().canvases.into_iter().filter(|c| !c.asset).collect();
    for c in &canvases {
        std::fs::write(dir.join(format!("{}.svg", safe(&c.name))), &c.svg).map_err(|e| e.to_string())?;
    }
    Ok(Some(format!("Exported {} SVGs to {}", canvases.len(), dir.display())))
}

#[tauri::command]
async fn export_one(canvas: u32, app: AppHandle, state: State<'_, AppState>) -> Result<Option<String>, String> {
    let (name, svg) = {
        let ws = state.0.lock().unwrap();
        let svg = ws.app.project.export_svg(canvas).map_err(|e| e.to_string())?;
        let name = ws.app.project.canvases.iter().find(|c| c.id == canvas).map(|c| c.name.clone()).unwrap_or("icon".into());
        (name, svg)
    };
    let Some(file) = app.dialog().file().add_filter("SVG", &["svg"]).set_file_name(format!("{}.svg", safe(&name))).blocking_save_file() else { return Ok(None) };
    let path = file.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, svg).map_err(|e| e.to_string())?;
    Ok(Some(format!("Saved {}", path.display())))
}

/// Shows the files folder in Finder.
#[tauri::command]
fn reveal_files(state: State<AppState>) -> Result<(), String> {
    let dir = state.0.lock().unwrap().dir().to_path_buf();
    std::process::Command::new("open").arg(dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}

fn safe(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() || "-_ .".contains(c) { c } else { '-' }).collect()
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("icon-builder"));
            // Files of this version live in their own folder; older families
            // (autosave.iconfamily next to it) are left untouched.
            app.manage(AppState(Mutex::new(Workspace::open(data_dir.join("files")))));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call, export_all, export_one, reveal_files])
        .run(tauri::generate_context!())
        .expect("error while running Icon Builder");
}
