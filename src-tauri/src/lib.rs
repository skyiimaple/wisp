mod autostart;
mod commands;
mod core;
mod settings;
mod sysproxy;
mod tray;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::core::{ensure_default_runtime_config, CoreManager};
use crate::settings::load_settings;
use crate::sysproxy::{apply_system_proxy, apply_tun_dns};

pub struct IdleLightweightController {
    generation: AtomicU64,
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

impl Default for IdleLightweightController {
    fn default() -> Self {
        Self::new()
    }
}

impl IdleLightweightController {
    pub fn new() -> Self {
        Self {
            generation: AtomicU64::new(0),
            task: Mutex::new(None),
        }
    }

    pub fn current_generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        let mut guard = self.task.lock().expect("idle lightweight task poisoned");
        if let Some(handle) = guard.take() {
            handle.abort();
        }
    }

    pub fn schedule(&self, app: AppHandle, delay_mins: u32) {
        let clamped_mins = delay_mins.clamp(1, 1440);
        let gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let mut guard = self.task.lock().expect("idle lightweight task poisoned");
        if let Some(prev) = guard.take() {
            prev.abort();
        }

        let delay = Duration::from_secs(u64::from(clamped_mins) * 60);
        let handle = tauri::async_runtime::spawn(async move {
            tokio::time::sleep(delay).await;
            let state = app.state::<AppState>();
            if state.idle_lightweight.current_generation() != gen {
                return;
            }
            if state.is_lightweight_mode() {
                return;
            }
            let settings = load_settings(&state.app_data_dir);
            if !settings.auto_lightweight_mode {
                return;
            }
            if let Some(window) = app.get_webview_window("main") {
                if !window.is_focused().unwrap_or(false) {
                    enter_lightweight_mode(&app, false);
                }
            }
        });
        *guard = Some(handle);
    }
}

pub struct AppState {
    pub app_data_dir: PathBuf,
    pub resource_dir: Option<PathBuf>,
    pub core: Arc<CoreManager>,
    pub lightweight_mode: AtomicBool,
    pub idle_lightweight: IdleLightweightController,
    pub tray: tray::TrayState,
}

impl AppState {
    pub fn is_lightweight_mode(&self) -> bool {
        self.lightweight_mode.load(Ordering::SeqCst)
    }
}

pub fn open_main_window(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.idle_lightweight.cancel();
    state.lightweight_mode.store(false, Ordering::SeqCst);

    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);

    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    } else {
        let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
            .title("Wisp")
            .inner_size(1060.0, 700.0)
            .min_inner_size(900.0, 640.0)
            .center()
            .build();
    }

    tray::sync_tray_interaction_mode(app, false);
    tray::refresh_tray(app);
}

pub fn enter_lightweight_mode(app: &AppHandle, defer_destroy: bool) {
    let state = app.state::<AppState>();
    state.idle_lightweight.cancel();
    state.lightweight_mode.store(true, Ordering::SeqCst);

    tray::sync_tray_interaction_mode(app, true);
    tray::refresh_tray(app);

    if defer_destroy {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(30)).await;
            let state = handle.state::<AppState>();
            if !state.is_lightweight_mode() {
                return;
            }
            if let Some(window) = handle.get_webview_window("main") {
                let _ = window.destroy();
            }
            #[cfg(target_os = "macos")]
            let _ = handle.set_activation_policy(tauri::ActivationPolicy::Accessory);
        });
    } else {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.destroy();
        }
        #[cfg(target_os = "macos")]
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    }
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
            let silent = settings.silent_start || std::env::args().any(|a| a == "--silent");

            app.manage(AppState {
                app_data_dir: app_data_dir.clone(),
                resource_dir: resource_dir.clone(),
                core: core.clone(),
                lightweight_mode: AtomicBool::new(silent),
                idle_lightweight: IdleLightweightController::new(),
                tray: tray::TrayState::new(),
            });

            tray::setup_tray(app.handle(), silent)?;

            let start_dir = app_data_dir;
            let start_res = resource_dir;
            let start_core = core;
            let start_handle = app.handle().clone();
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
                tray::refresh_tray_now(&start_handle).await;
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
                match event {
                    WindowEvent::Destroyed => {
                        let app = window.app_handle();
                        let state = app.state::<AppState>();
                        state.idle_lightweight.cancel();
                        state.lightweight_mode.store(true, Ordering::SeqCst);
                        #[cfg(target_os = "macos")]
                        let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                        tray::sync_tray_interaction_mode(app, true);
                        tray::refresh_tray(app);
                    }
                    WindowEvent::Focused(true) => {
                        window
                            .app_handle()
                            .state::<AppState>()
                            .idle_lightweight
                            .cancel();
                    }
                    WindowEvent::Focused(false) => {
                        let app = window.app_handle();
                        let state = app.state::<AppState>();
                        if !state.is_lightweight_mode() {
                            let settings = load_settings(&state.app_data_dir);
                            if settings.auto_lightweight_mode
                                && settings.auto_lightweight_delay_mins > 0
                            {
                                state
                                    .idle_lightweight
                                    .schedule(app.clone(), settings.auto_lightweight_delay_mins);
                            }
                        }
                    }
                    _ => {}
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
            commands::enter_lightweight_mode,
            commands::set_auto_lightweight,
            commands::check_core_release,
            commands::load_backend_secrets,
            commands::save_backend_secrets,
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
