#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use icon_core::{library, Workspace};
use serde::Serialize;
use std::sync::Mutex;
use tauri::State;

struct AppState(Mutex<Workspace>);
type Res<T> = Result<T, String>;

#[derive(Serialize)]
struct LibraryItem {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    svg: String,
}

#[derive(Serialize)]
struct Library {
    categories: &'static [library::Category],
    primitives: Vec<LibraryItem>,
}

#[tauri::command]
fn get_library() -> Library {
    Library {
        categories: library::CATEGORIES,
        primitives: library::PRIMITIVES
            .iter()
            .map(|p| LibraryItem { id: p.id, name: p.name, category: p.category, svg: library::preview_svg(p) })
            .collect(),
    }
}

#[tauri::command]
fn get_workspace(state: State<AppState>) -> Workspace {
    state.0.lock().unwrap().clone()
}

#[tauri::command]
fn add_artboard(state: State<AppState>) -> Workspace {
    let mut w = state.0.lock().unwrap();
    w.add_artboard();
    w.clone()
}

#[tauri::command]
fn add_shape(artboard: u32, primitive: String, state: State<AppState>) -> Res<(u32, Workspace)> {
    let mut w = state.0.lock().unwrap();
    let id = w.add_shape(artboard, &primitive).map_err(|e| e.to_string())?;
    Ok((id, w.clone()))
}

#[tauri::command]
fn move_shape(artboard: u32, shape: u32, x: f64, y: f64, state: State<AppState>) -> Res<Workspace> {
    let mut w = state.0.lock().unwrap();
    w.move_shape(artboard, shape, x, y).map_err(|e| e.to_string())?;
    Ok(w.clone())
}

#[tauri::command]
fn delete_shape(artboard: u32, shape: u32, state: State<AppState>) -> Res<Workspace> {
    let mut w = state.0.lock().unwrap();
    w.delete_shape(artboard, shape).map_err(|e| e.to_string())?;
    Ok(w.clone())
}

#[tauri::command]
fn export_svg(artboard: u32, state: State<AppState>) -> Res<String> {
    state.0.lock().unwrap().export_svg(artboard).map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .manage(AppState(Mutex::new(Workspace::new())))
        .invoke_handler(tauri::generate_handler![
            get_library, get_workspace, add_artboard, add_shape, move_shape, delete_shape, export_svg
        ])
        .run(tauri::generate_context!())
        .expect("error while running Icon Builder");
}
