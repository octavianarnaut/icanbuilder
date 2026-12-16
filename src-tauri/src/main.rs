#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use icon_core::api::App;
use serde_json::Value;
use std::sync::Mutex;
use tauri::State;

struct AppState(Mutex<App>);

/// Single entry point; every command lives in `icon_core::api`.
#[tauri::command]
fn call(cmd: String, args: Value, state: State<AppState>) -> Result<Value, String> {
    state.0.lock().unwrap().call(&cmd, &args)
}

fn main() {
    tauri::Builder::default()
        .manage(AppState(Mutex::new(App::default())))
        .invoke_handler(tauri::generate_handler![call])
        .run(tauri::generate_context!())
        .expect("error while running Icon Builder");
}
