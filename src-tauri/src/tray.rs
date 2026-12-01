use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuBuilder, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::core::check_tun_privilege;
use crate::open_main_window;
use crate::settings::{load_settings, save_settings, WispSettings};
use crate::sysproxy::{apply_system_proxy, apply_tun_dns};
use crate::AppState;

const TRAY_ID: &str = "wisp-tray";

fn format_tray_tooltip(settings: &WispSettings) -> String {
    let mode_label = match settings.mode.as_str() {
        "global" => "全局模式",
        "direct" => "直连模式",
        _ => "规则模式",
    };
    let mut parts = vec!["Wisp", mode_label];
    if settings.system_proxy {
        parts.push("系统代理");
    }
    if settings.tun_enabled {
        parts.push("TUN");
    }
    parts.join(" · ")
}

fn build_tray_menu(app: &AppHandle, settings: &WispSettings) -> tauri::Result<Menu<tauri::Wry>> {
    let open_item = MenuItem::with_id(app, "open", "打开 Wisp", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sysproxy_item = CheckMenuItem::with_id(
        app,
        "sysproxy",
        "系统代理",
        true,
        settings.system_proxy,
        None::<&str>,
    )?;
    let tun_item = CheckMenuItem::with_id(
        app,
        "tun",
        "TUN 虚拟网卡",
        true,
        settings.tun_enabled,
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let mode_rule = CheckMenuItem::with_id(
        app,
        "mode_rule",
        "规则模式",
        true,
        settings.mode == "rule",
        None::<&str>,
    )?;
    let mode_global = CheckMenuItem::with_id(
        app,
        "mode_global",
        "全局模式",
        true,
        settings.mode == "global",
        None::<&str>,
    )?;
    let mode_direct = CheckMenuItem::with_id(
        app,
        "mode_direct",
        "直连模式",
        true,
        settings.mode == "direct",
        None::<&str>,
    )?;
    let sep3 = PredefinedMenuItem::separator(app)?;
    let reload_item = MenuItem::with_id(app, "reload", "重载配置", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出 Wisp", true, None::<&str>)?;

    MenuBuilder::new(app)
        .items(&[
            &open_item,
            &sep1,
            &sysproxy_item,
            &tun_item,
            &sep2,
            &mode_rule,
            &mode_global,
            &mode_direct,
            &sep3,
            &reload_item,
            &quit_item,
        ])
        .build()
}

pub fn refresh_tray(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let state = app.state::<AppState>();
        let settings = load_settings(&state.app_data_dir);
        if let Ok(menu) = build_tray_menu(app, &settings) {
            let _ = tray.set_menu(Some(menu));
        }
        let _ = tray.set_tooltip(Some(format_tray_tooltip(&settings)));
    }
}

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let state = app.state::<AppState>();
    let settings = load_settings(&state.app_data_dir);
    let menu = build_tray_menu(app, &settings)?;
    let tooltip = format_tray_tooltip(&settings);
    let icon = Image::from_bytes(include_bytes!("../icons/tray-icon.png"))?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(&tooltip)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                open_main_window(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => open_main_window(app),
            "sysproxy" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<AppState>();
                    let mut settings = load_settings(&state.app_data_dir);
                    let next = !settings.system_proxy;
                    if apply_system_proxy(next, settings.mixed_port).is_ok() {
                        settings.system_proxy = next;
                        let _ = save_settings(&state.app_data_dir, &settings);
                        refresh_tray(&handle);
                        let _ = handle.emit("wisp://state-changed", ());
                    }
                });
            }
            "tun" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<AppState>();
                    let mut settings = load_settings(&state.app_data_dir);
                    let next = !settings.tun_enabled;
                    if next {
                        let priv_status = check_tun_privilege(
                            settings.core_path.as_deref(),
                            &state.app_data_dir,
                        );
                        if !priv_status.authorized {
                            open_main_window(&handle);
                            refresh_tray(&handle);
                            return;
                        }
                    }
                    settings.tun_enabled = next;
                    let _ = save_settings(&state.app_data_dir, &settings);
                    if state.core.get_status().running {
                        let patch = if next {
                            serde_json::json!({
                                "tun": {
                                    "enable": true,
                                    "stack": settings.tun_stack,
                                    "auto-route": settings.tun_auto_route,
                                    "auto-detect-interface": settings.tun_auto_detect_interface,
                                    "strict-route": settings.tun_strict_route,
                                    "endpoint-independent-nat": true,
                                    "mtu": settings.tun_mtu,
                                    "dns-hijack": ["any:53", "tcp://any:53"]
                                }
                            })
                        } else {
                            serde_json::json!({ "tun": { "enable": false } })
                        };
                        if state.core.patch_configs(patch).await.is_err() {
                            let _ = state
                                .core
                                .restart(&state.app_data_dir, &settings, state.resource_dir.as_deref())
                                .await;
                        }
                        if next {
                            tokio::time::sleep(Duration::from_millis(250)).await;
                            if state.core.is_tun_active().await {
                                let _ = apply_tun_dns(&state.app_data_dir, true);
                            } else {
                                settings.tun_enabled = false;
                                let _ = save_settings(&state.app_data_dir, &settings);
                                let _ = apply_tun_dns(&state.app_data_dir, false);
                            }
                        } else {
                            let _ = apply_tun_dns(&state.app_data_dir, false);
                        }
                        state
                            .core
                            .refresh_runtime_conflicts(&state.app_data_dir, &settings)
                            .await;
                    } else {
                        let _ = apply_tun_dns(&state.app_data_dir, false);
                    }
                    refresh_tray(&handle);
                    let _ = handle.emit("wisp://state-changed", ());
                });
            }
            "mode_rule" | "mode_global" | "mode_direct" => {
                let mode = event.id.as_ref().trim_start_matches("mode_").to_string();
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<AppState>();
                    let _ = state.core.patch_mode(&mode).await;
                    let mut settings = load_settings(&state.app_data_dir);
                    settings.mode = mode;
                    let _ = save_settings(&state.app_data_dir, &settings);
                    refresh_tray(&handle);
                    let _ = handle.emit("wisp://state-changed", ());
                });
            }
            "reload" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<AppState>();
                    let _ = state
                        .core
                        .reload_config(&state.app_data_dir, state.resource_dir.as_deref())
                        .await;
                    let _ = handle.emit("wisp://state-changed", ());
                });
            }
            "quit" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<AppState>();
                    let settings = load_settings(&state.app_data_dir);
                    if settings.system_proxy {
                        let _ = apply_system_proxy(false, 0);
                    }
                    let _ = apply_tun_dns(&state.app_data_dir, false);
                    state.core.shutdown_cleanly(settings.tun_enabled).await;
                    handle.exit(0);
                });
            }
            _ => {}
        });

    #[cfg(target_os = "macos")]
    {
        builder = builder.icon_templated(icon);
    }
    #[cfg(not(target_os = "macos"))]
    {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}
