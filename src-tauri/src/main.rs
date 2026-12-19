#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
mod applications;
mod commands;
mod prompt_apps;
mod updates;

use commands::{Desktop, Operation};
use serde_json::Value;
use sops_core::profile::Profile;
use tauri::{Manager, State};
use updates::{app_version, install_update, prepare_update, Updates};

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

#[cfg(target_os = "macos")]
fn mac_menu(app: &tauri::AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem, MenuItemKind};

    let menu = Menu::default(app)?;
    if let Some(MenuItemKind::Submenu(application)) = menu.items()?.first() {
        let items = application.items()?;
        if let Some(MenuItemKind::Predefined(_)) = items.last() {
            application.remove_at(items.len() - 1)?;
            application.append(&MenuItem::with_id(
                app,
                "save-and-quit",
                "Quit SOPs",
                true,
                Some("Cmd+Q"),
            )?)?;
        }
    }
    Ok(menu)
}

fn main() {
    let profile = Profile::discover().expect("No local data folder available");
    let disposable = profile.disposable;
    let desktop = Desktop::new(profile);
    let startup = desktop.clone();
    let builder = tauri::Builder::default();
    let builder = if disposable || cfg!(debug_assertions) {
        builder
    } else {
        builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
    };
    #[cfg(target_os = "macos")]
    let builder = builder.menu(mac_menu).on_menu_event(|app, event| {
        if event.id() == "save-and-quit" {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.close();
            }
        }
    });
    builder
        .manage(desktop)
        .manage(Updates::new(disposable))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .setup(move |_| {
            tauri::async_runtime::spawn_blocking(move || {
                let _ = startup.resume();
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            run,
            app_version,
            prepare_update,
            install_update,
            #[cfg(target_os = "macos")]
            applications::install_in_applications
        ])
        .run(tauri::generate_context!())
        .expect("Could not start SOPs");
}
