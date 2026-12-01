mod autostart;
mod commands;
mod core;
mod settings;
mod sysproxy;
mod tray;

use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::core::{ensure_default_runtime_config, CoreManager};
use crate::settings::load_settings;
use crate::sysproxy::{apply_system_proxy, apply_tun_dns};

pub struct AppState {
    pub app_data_dir: PathBuf,
    pub resource_dir: Option<PathBuf>,
    pub core: Arc<CoreManager>,
}

pub fn open_main_window(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);

    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }

    let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Wisp")
        .inner_size(1060.0, 700.0)
        .min_inner_size(900.0, 640.0)
        .center()
        .build();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir()?;
            let resource_dir = app.path().resource_dir().ok();
            let core = Arc::new(CoreManager::new());

            let settings = load_settings(&app_data_dir);
            let _ = ensure_default_runtime_config(&app_data_dir, &settings);

            app.manage(AppState {
                app_data_dir: app_data_dir.clone(),
                resource_dir: resource_dir.clone(),
                core: core.clone(),
            });

            tray::setup_tray(app.handle())?;

            let start_dir = app_data_dir;
            let start_res = resource_dir;
            let start_core = core;
            let start_handle = app.handle().clone();
            let silent = settings.silent_start || std::env::args().any(|a| a == "--silent");
            tauri::async_runtime::spawn(async move {
                let status = start_core
                    .start(&start_dir, &settings, start_res.as_deref())
                    .await;
                if settings.system_proxy {
                    let has_port_conflict = status
                        .as_ref()
                        .ok()
                        .and_then(|s| s.last_error.as_deref())
                        .map(|msg| msg.contains("绑定失败"))
                        .unwrap_or(false);
                    if status.as_ref().map(|s| s.running).unwrap_or(false) && !has_port_conflict {
                        let _ = apply_system_proxy(true, settings.mixed_port);
                    }
                }
                if settings.tun_enabled && start_core.is_tun_active().await {
                    let _ = apply_tun_dns(&start_dir, true);
                } else {
                    let _ = apply_tun_dns(&start_dir, false);
                }
                tray::refresh_tray(&start_handle);
                let _ = start_handle.emit("wisp://state-changed", ());
            });

            if silent {
                #[cfg(target_os = "macos")]
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            } else {
                open_main_window(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::Destroyed = event {
                    #[cfg(target_os = "macos")]
                    let _ = window
                        .app_handle()
                        .set_activation_policy(tauri::ActivationPolicy::Accessory);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_core_status,
            commands::mihomo_request,
            commands::start_core,
            commands::stop_core,
            commands::restart_core,
            commands::reload_core,
            commands::detect_core_path,
            commands::get_settings,
            commands::update_settings,
            commands::set_system_proxy,
            commands::set_mode,
            commands::fetch_subscription,
            commands::list_profiles,
            commands::save_profile_raw,
            commands::read_profile_raw,
            commands::delete_profile,
            commands::write_runtime_config,
            commands::get_app_paths,
            commands::read_core_log,
            commands::check_tun_privilege,
            commands::grant_tun_privilege,
            commands::revoke_tun_privilege,
            commands::set_tun_enabled,
            commands::patch_runtime_config,
            commands::open_external_url,
            commands::check_connectivity,
            commands::set_auto_launch,
            commands::set_silent_start,
            commands::check_core_release,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Wisp");

    app.run(|app_handle, event| match event {
        RunEvent::ExitRequested { api, code, .. } => {
            if code.is_none() {
                api.prevent_exit();
            }
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen {
            has_visible_windows,
            ..
        } => {
            if !has_visible_windows {
                open_main_window(app_handle);
            }
        }
        RunEvent::Exit => {
            let state = app_handle.state::<AppState>();
            let settings = load_settings(&state.app_data_dir);
            if settings.system_proxy {
                let _ = apply_system_proxy(false, 0);
            }
            let _ = apply_tun_dns(&state.app_data_dir, false);
            tauri::async_runtime::block_on(state.core.shutdown_cleanly(settings.tun_enabled));
        }
        _ => {}
    });
}
