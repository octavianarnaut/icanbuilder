#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use icon_core::{Document, ShapeKind};
use std::sync::Mutex;
use tauri::State;

struct AppState(Mutex<Document>);

#[tauri::command]
fn get_document(state: State<AppState>) -> Document {
    state.0.lock().unwrap().clone()
}

#[tauri::command]
fn add_shape(kind: ShapeKind, state: State<AppState>) -> Document {
    let mut doc = state.0.lock().unwrap();
    doc.add(kind);
    doc.clone()
}

#[tauri::command]
fn export_svg(state: State<AppState>) -> String {
    state.0.lock().unwrap().to_svg()
}

fn main() {
    tauri::Builder::default()
        .manage(AppState(Mutex::new(Document::new())))
        .invoke_handler(tauri::generate_handler![get_document, add_shape, export_svg])
        .run(tauri::generate_context!())
        .expect("error while running Icon Builder");
}
