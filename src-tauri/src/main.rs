#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Tauri shell. Every editing command lives in `icon_core::api`; this file adds
//! storage: the open family is saved to disk after every change (like Figma,
//! there is no "unsaved" state), and the app reopens it on launch. With no file
//! chosen yet, it saves to an autosave file in the app's data folder.

use icon_core::api::App;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

const EXT: &str = "iconfamily";

struct Doc {
    app: App,
    /// The family file; `None` means the autosave in the data folder.
    path: Option<PathBuf>,
    data_dir: PathBuf,
}

impl Doc {
    fn autosave_path(&self) -> PathBuf {
        self.data_dir.join(format!("autosave.{EXT}"))
    }
    fn target(&self) -> PathBuf {
        self.path.clone().unwrap_or_else(|| self.autosave_path())
    }
    fn write(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(&self.app.project).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&self.data_dir).map_err(|e| e.to_string())?;
        std::fs::write(self.target(), json).map_err(|e| format!("couldn't save: {e}"))?;
        let last = json!({ "path": self.path });
        let _ = std::fs::write(self.data_dir.join("last.json"), last.to_string());
        Ok(())
    }
    fn read(&mut self, path: PathBuf) -> Result<(), String> {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("couldn't open: {e}"))?;
        let project: Value = serde_json::from_str(&text).map_err(|_| "that file isn't an icon family".to_string())?;
        self.app.call("load", &json!({ "project": project, "fresh": true }))?;
        Ok(())
    }
    fn info(&self) -> Value {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Untitled family".into());
        json!({ "name": name, "path": self.path, "saved_to": self.target() })
    }
}

struct AppState(Mutex<Doc>);

const READ_ONLY: &[&str] = &["get_library", "get_project", "export_svg", "save"];

/// Editing entry point; saves to disk after every change.
#[tauri::command]
fn call(cmd: String, args: Value, state: State<AppState>) -> Result<Value, String> {
    let mut doc = state.0.lock().unwrap();
    let out = doc.app.call(&cmd, &args)?;
    if !READ_ONLY.contains(&cmd.as_str()) {
        doc.write()?;
    }
    Ok(out)
}

#[tauri::command]
fn doc_info(state: State<AppState>) -> Value {
    state.0.lock().unwrap().info()
}

fn view(doc: &mut Doc) -> Result<Value, String> {
    let mut v = doc.app.call("get_project", &json!({}))?;
    v["doc"] = doc.info();
    Ok(v)
}

#[tauri::command]
async fn file_open(app: AppHandle, state: State<'_, AppState>) -> Result<Option<Value>, String> {
    let Some(file) = app.dialog().file().add_filter("Icon family", &[EXT, "json"]).blocking_pick_file() else { return Ok(None) };
    let path = file.into_path().map_err(|e| e.to_string())?;
    let mut doc = state.0.lock().unwrap();
    doc.read(path.clone())?;
    doc.path = Some(path);
    doc.write()?;
    Ok(Some(view(&mut doc)?))
}

#[tauri::command]
async fn file_save_as(app: AppHandle, state: State<'_, AppState>) -> Result<Option<Value>, String> {
    let name = format!("{}.{EXT}", state.0.lock().unwrap().info()["name"].as_str().unwrap_or("Icons"));
    let Some(file) = app.dialog().file().add_filter("Icon family", &[EXT]).set_file_name(&name).blocking_save_file() else { return Ok(None) };
    let path = file.into_path().map_err(|e| e.to_string())?;
    let mut doc = state.0.lock().unwrap();
    doc.path = Some(path);
    doc.write()?;
    Ok(Some(view(&mut doc)?))
}

/// Starts a new family. It lives in the autosave until it's given a file.
#[tauri::command]
fn file_new(sample: bool, state: State<AppState>) -> Result<Value, String> {
    let mut doc = state.0.lock().unwrap();
    doc.app = App::default();
    if !sample {
        let empty = serde_json::to_value(icon_core::Project::empty()).unwrap();
        doc.app.call("load", &json!({ "project": empty, "fresh": true }))?;
    }
    doc.path = None;
    doc.write()?;
    view(&mut doc)
}

/// Writes every canvas as `<name>.svg` into a folder the user picks.
#[tauri::command]
async fn export_all(app: AppHandle, state: State<'_, AppState>) -> Result<Option<String>, String> {
    let Some(dir) = app.dialog().file().blocking_pick_folder() else { return Ok(None) };
    let dir = dir.into_path().map_err(|e| e.to_string())?;
    let doc = state.0.lock().unwrap();
    let canvases = doc.app.project.view().canvases;
    for c in &canvases {
        std::fs::write(dir.join(format!("{}.svg", safe(&c.name))), &c.svg).map_err(|e| e.to_string())?;
    }
    Ok(Some(format!("Exported {} SVGs to {}", canvases.len(), dir.display())))
}

#[tauri::command]
async fn export_one(canvas: u32, app: AppHandle, state: State<'_, AppState>) -> Result<Option<String>, String> {
    let (name, svg) = {
        let doc = state.0.lock().unwrap();
        let svg = doc.app.project.export_svg(canvas).map_err(|e| e.to_string())?;
        let name = doc.app.project.view().canvases.into_iter().find(|c| c.id == canvas).map(|c| c.name).unwrap_or("icon".into());
        (name, svg)
    };
    let Some(file) = app.dialog().file().add_filter("SVG", &["svg"]).set_file_name(format!("{}.svg", safe(&name))).blocking_save_file() else { return Ok(None) };
    let path = file.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, svg).map_err(|e| e.to_string())?;
    Ok(Some(format!("Saved {}", path.display())))
}

fn safe(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() || "-_ .".contains(c) { c } else { '-' }).collect()
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("icon-builder"));
            let mut doc = Doc { app: App::default(), path: None, data_dir };
            // Reopen the last family: its file if it had one, else the autosave.
            let last: Option<PathBuf> = std::fs::read_to_string(doc.data_dir.join("last.json"))
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .and_then(|v| v["path"].as_str().map(PathBuf::from));
            if let Some(p) = last.filter(|p| p.exists()) {
                if doc.read(p.clone()).is_ok() {
                    doc.path = Some(p);
                }
            } else if doc.autosave_path().exists() {
                let p = doc.autosave_path();
                let _ = doc.read(p);
            }
            app.manage(AppState(Mutex::new(doc)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call, doc_info, file_open, file_save_as, file_new, export_all, export_one])
        .run(tauri::generate_context!())
        .expect("error while running Icon Builder");
}
