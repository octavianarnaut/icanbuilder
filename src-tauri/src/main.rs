#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use icon_core::{library, Element, Workspace, WorkspaceView};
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
    directions: Vec<u8>,
    default_direction: u8,
    span: f64,
    min_size: i32,
    max_size: i32,
    size_step: i32,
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
            .map(|p| {
                let mut w = Workspace::new();
                let a = w.artboards[0].id;
                w.add_shape(a, p.id).unwrap();
                let svg: String = w.view().artboards[0].shapes[0].elements.iter().map(Element::to_svg).collect();
                LibraryItem {
                    id: p.id,
                    name: p.name,
                    category: p.category,
                    svg,
                    directions: p.directions.allowed(),
                    default_direction: p.default_direction,
                    span: p.span,
                    min_size: library::MIN_SIZE,
                    max_size: p.max_size(),
                    size_step: library::SIZE_STEP,
                }
            })
            .collect(),
    }
}

fn with<T>(state: &State<AppState>, f: impl FnOnce(&mut Workspace) -> Result<T, icon_core::Error>) -> Res<(T, WorkspaceView)> {
    let mut w = state.0.lock().unwrap();
    let t = f(&mut w).map_err(|e| e.to_string())?;
    Ok((t, w.view()))
}

#[tauri::command]
fn get_workspace(state: State<AppState>) -> WorkspaceView {
    state.0.lock().unwrap().view()
}

#[tauri::command]
fn add_artboard(state: State<AppState>) -> Res<WorkspaceView> {
    Ok(with(&state, |w| Ok(w.add_artboard()))?.1)
}

#[tauri::command]
fn add_shape(artboard: u32, primitive: String, state: State<AppState>) -> Res<(u32, WorkspaceView)> {
    with(&state, |w| w.add_shape(artboard, &primitive))
}

#[tauri::command]
fn move_shape(artboard: u32, shape: u32, x: f64, y: f64, state: State<AppState>) -> Res<WorkspaceView> {
    Ok(with(&state, |w| w.move_shape(artboard, shape, x, y))?.1)
}

#[tauri::command]
fn set_direction(artboard: u32, shape: u32, direction: u8, state: State<AppState>) -> Res<WorkspaceView> {
    Ok(with(&state, |w| w.set_direction(artboard, shape, direction))?.1)
}

#[tauri::command]
fn set_size(artboard: u32, shape: u32, size: i32, state: State<AppState>) -> Res<WorkspaceView> {
    Ok(with(&state, |w| w.set_size(artboard, shape, size))?.1)
}

#[tauri::command]
fn set_gap(gap: f64, state: State<AppState>) -> Res<WorkspaceView> {
    Ok(with(&state, |w| Ok(w.set_gap(gap)))?.1)
}

#[tauri::command]
fn delete_shape(artboard: u32, shape: u32, state: State<AppState>) -> Res<WorkspaceView> {
    Ok(with(&state, |w| w.delete_shape(artboard, shape))?.1)
}

#[tauri::command]
fn export_svg(artboard: u32, state: State<AppState>) -> Res<String> {
    state.0.lock().unwrap().export_svg(artboard).map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .manage(AppState(Mutex::new(Workspace::new())))
        .invoke_handler(tauri::generate_handler![
            get_library, get_workspace, add_artboard, add_shape, move_shape,
            set_direction, set_size, set_gap, delete_shape, export_svg
        ])
        .run(tauri::generate_context!())
        .expect("error while running Icon Builder");
}
