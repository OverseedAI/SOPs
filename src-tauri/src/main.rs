#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

use commands::{Desktop, Operation};
use serde_json::Value;
use sops_core::{pairing::Hub, profile::Profile};
use tauri::State;

#[tauri::command]
async fn run(
    desktop: State<'_, Desktop>,
    app: tauri::AppHandle,
    request: Operation,
) -> Result<Value, String> {
    let service = desktop.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.execute(&app, request))
        .await
        .map_err(|_| "SOPs could not complete that operation. Try again.".to_owned())?
        .map_err(|error| error.to_string())
}

fn main() {
    let profile = Profile::discover().expect("No local data folder available");
    let hub = Hub::new(profile.clone());
    let startup = hub.clone();
    tauri::Builder::default()
        .manage(Desktop { profile, hub })
        .plugin(tauri_plugin_dialog::init())
        .setup(move |_| {
            tauri::async_runtime::spawn_blocking(move || {
                let _ = startup.resume();
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![run])
        .run(tauri::generate_context!())
        .expect("Could not start SOPs");
}
