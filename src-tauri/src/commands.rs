use serde::{Deserialize, Serialize};
use std::fs;
use std::process::Command;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

use crate::autostart::set_auto_launch as apply_auto_launch;
use crate::core::{
    check_tun_privilege as core_check_tun_privilege, detect_mihomo_binary,
    grant_tun_privilege as core_grant_tun_privilege, read_last_mihomo_error,
    revoke_tun_privilege as core_revoke_tun_privilege, CoreStatus, TunPrivilegeStatus,
};
use crate::settings::{
    load_profiles, load_settings, save_profiles, save_settings, ProfileMeta, SubscriptionUserInfo,
    WispSettings,
};
use crate::sysproxy::{apply_system_proxy, apply_tun_dns};
use crate::tray::refresh_tray;
use crate::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchedSubscription {
    pub body: String,
    pub userinfo: Option<SubscriptionUserInfo>,
    pub filename: Option<String>,
    pub home_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPaths {
    pub app_data_dir: String,
    pub runtime_config_path: String,
}

fn default_tun_stack() -> String {
    "gvisor".to_string()
}

fn default_true() -> bool {
    true
}

fn default_tun_mtu() -> u16 {
    1500
}

fn default_auto_lightweight_delay_mins() -> u32 {
    10
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettingsPayload {
    pub mixed_port: u16,
    pub allow_lan: bool,
    pub mode: String,
    pub log_level: String,
    pub system_proxy: bool,
    pub core_path: Option<String>,
    pub active_profile_id: Option<String>,
    #[serde(default)]
    pub tun_enabled: bool,
    #[serde(default = "default_tun_stack")]
    pub tun_stack: String,
    #[serde(default = "default_true")]
    pub tun_auto_route: bool,
    #[serde(default = "default_true")]
    pub tun_auto_detect_interface: bool,
    #[serde(default)]
    pub tun_strict_route: bool,
    #[serde(default = "default_tun_mtu")]
    pub tun_mtu: u16,
    #[serde(default)]
    pub ipv6: bool,
    #[serde(default)]
    pub auto_update_interval_mins: u32,
    #[serde(default)]
    pub auto_launch: bool,
    #[serde(default)]
    pub silent_start: bool,
    #[serde(default)]
    pub auto_lightweight_mode: bool,
    #[serde(default = "default_auto_lightweight_delay_mins")]
    pub auto_lightweight_delay_mins: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreReleaseInfo {
    pub latest_version: String,
    pub release_url: String,
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectivityTarget {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectivityResult {
    pub name: String,
    pub url: String,
    pub ok: bool,
    pub latency_ms: Option<u64>,
    pub status: Option<u16>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectivityReport {
    pub exit_ip: Option<String>,
    pub via_proxy: bool,
    pub results: Vec<ConnectivityResult>,
}

fn validate_profile_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 64 {
        return Err("无效的配置 ID 长度".to_string());
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("配置 ID 包含非法字符".to_string());
    }
    Ok(())
}

fn validate_settings_payload(payload: &UpdateSettingsPayload) -> Result<(), String> {
    if payload.mixed_port < 1024 {
        return Err("混合端口不能小于 1024".to_string());
    }
    if payload.tun_mtu < 1280 {
        return Err("TUN MTU 不能小于 1280".to_string());
    }
    if !matches!(payload.mode.as_str(), "rule" | "global" | "direct") {
        return Err(format!("不支持的路由模式: {}", payload.mode));
    }
    if !matches!(
        payload.log_level.as_str(),
        "silent" | "error" | "warning" | "info" | "debug"
    ) {
        return Err(format!("不支持的日志级别: {}", payload.log_level));
    }
    if !matches!(payload.tun_stack.as_str(), "mixed" | "system" | "gvisor") {
        return Err(format!("不支持的 TUN 协议栈: {}", payload.tun_stack));
    }
    if !(1..=1440).contains(&payload.auto_lightweight_delay_mins) {
        return Err("自动进入轻量模式延迟必须在 1 到 1440 分钟之间".to_string());
    }
    Ok(())
}

fn parse_userinfo_header(header: &str) -> Option<SubscriptionUserInfo> {
    let mut upload = 0u64;
    let mut download = 0u64;
    let mut total = 0u64;
    let mut expire = None;
    let mut found = false;

    for part in header.split(';') {
        let mut kv = part.trim().splitn(2, '=');
        let key = kv.next()?.trim().to_ascii_lowercase();
        let val = kv.next()?.trim().parse::<u64>().ok();
        match (key.as_str(), val) {
            ("upload", Some(v)) => {
                upload = v;
                found = true;
            }
            ("download", Some(v)) => {
                download = v;
                found = true;
            }
            ("total", Some(v)) => {
                total = v;
                found = true;
            }
            ("expire", Some(v)) => {
                expire = Some(v);
                found = true;
            }
            _ => {}
        }
    }

    if found {
        Some(SubscriptionUserInfo {
            upload,
            download,
            total,
            expire,
        })
    } else {
        None
    }
}

fn parse_filename_header(header: &str) -> Option<String> {
    for part in header.split(';') {
        let trimmed = part.trim();
        if let Some(rest) = trimmed.strip_prefix("filename=") {
            let clean = rest.trim_matches('"').trim();
            if !clean.is_empty() {
                return Some(clean.to_string());
            }
        }
    }
    None
}

fn parse_home_url_header(header: &str) -> Option<String> {
    let trimmed = header.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))?;
    if rest.is_empty() || rest.starts_with('/') {
        return None;
    }
    Some(trimmed.to_string())
}

#[tauri::command]
pub fn get_core_status(state: State<AppState>) -> CoreStatus {
    state.core.get_status()
}

#[tauri::command]
pub async fn mihomo_request(
    app: AppHandle,
    state: State<'_, AppState>,
    method: String,
    path: String,
    body: Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    let res = state.core.api_request(&method, &path, body).await;
    if res.is_ok() && method.eq_ignore_ascii_case("PUT") && path.starts_with("/proxies/") {
        refresh_tray(&app);
    }
    res
}

#[tauri::command]
pub async fn start_core(app: AppHandle, state: State<'_, AppState>) -> Result<CoreStatus, String> {
    let settings = load_settings(&state.app_data_dir);
    let status = state
        .core
        .start(
            &state.app_data_dir,
            &settings,
            state.resource_dir.as_deref(),
        )
        .await;
    refresh_tray(&app);
    status
}

#[tauri::command]
pub fn stop_core(app: AppHandle, state: State<AppState>) -> CoreStatus {
    state.core.stop_sync();
    refresh_tray(&app);
    state.core.get_status()
}

#[tauri::command]
pub async fn restart_core(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CoreStatus, String> {
    let settings = load_settings(&state.app_data_dir);
    let status = state
        .core
        .restart(
            &state.app_data_dir,
            &settings,
            state.resource_dir.as_deref(),
        )
        .await;
    refresh_tray(&app);
    status
}

#[tauri::command]
pub async fn reload_core(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let res = state
        .core
        .reload_config(&state.app_data_dir, state.resource_dir.as_deref())
        .await;
    refresh_tray(&app);
    res
}

#[tauri::command]
pub fn detect_core_path(state: State<AppState>) -> Option<String> {
    let settings = load_settings(&state.app_data_dir);
    detect_mihomo_binary(settings.core_path.as_deref(), &state.app_data_dir)
        .map(|p| p.to_string_lossy().to_string())
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> WispSettings {
    load_settings(&state.app_data_dir)
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    payload: UpdateSettingsPayload,
) -> Result<WispSettings, String> {
    validate_settings_payload(&payload)?;
    let prev = load_settings(&state.app_data_dir);
    let next = WispSettings {
        mixed_port: payload.mixed_port,
        allow_lan: payload.allow_lan,
        mode: payload.mode,
        log_level: payload.log_level,
        system_proxy: payload.system_proxy,
        core_path: payload.core_path.filter(|s| !s.trim().is_empty()),
        active_profile_id: payload.active_profile_id,
        tun_enabled: payload.tun_enabled,
        tun_stack: payload.tun_stack,
        tun_auto_route: payload.tun_auto_route,
        tun_auto_detect_interface: payload.tun_auto_detect_interface,
        tun_strict_route: payload.tun_strict_route,
        tun_mtu: payload.tun_mtu,
        ipv6: payload.ipv6,
        auto_update_interval_mins: payload.auto_update_interval_mins,
        auto_launch: payload.auto_launch,
        silent_start: payload.silent_start,
        auto_lightweight_mode: payload.auto_lightweight_mode,
        auto_lightweight_delay_mins: payload.auto_lightweight_delay_mins,
        config_version: prev
            .config_version
            .max(crate::settings::CURRENT_CONFIG_VERSION),
    };

    if !next.auto_lightweight_mode {
        state.idle_lightweight.cancel();
    }

    if next.auto_launch != prev.auto_launch
        || (next.auto_launch && next.silent_start != prev.silent_start)
    {
        apply_auto_launch(next.auto_launch, next.silent_start)?;
    }

    if next.system_proxy && (!prev.system_proxy || prev.mixed_port != next.mixed_port) {
        apply_system_proxy(true, next.mixed_port)?;
    } else if !next.system_proxy && prev.system_proxy {
        apply_system_proxy(false, 0)?;
    }

    save_settings(&state.app_data_dir, &next)?;
    refresh_tray(&app);
    let _ = app.emit("wisp://state-changed", ());
    Ok(next)
}

#[tauri::command]
pub fn set_system_proxy(
    app: AppHandle,
    state: State<AppState>,
    enable: bool,
) -> Result<WispSettings, String> {
    let mut settings = load_settings(&state.app_data_dir);
    apply_system_proxy(enable, settings.mixed_port)?;
    settings.system_proxy = enable;
    save_settings(&state.app_data_dir, &settings)?;
    refresh_tray(&app);
    let _ = app.emit("wisp://state-changed", ());
    Ok(settings)
}

#[tauri::command]
pub async fn set_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    mode: String,
) -> Result<WispSettings, String> {
    if !matches!(mode.as_str(), "rule" | "global" | "direct") {
        return Err(format!("Unsupported mode: {mode}"));
    }
    if state.core.get_status().running {
        state.core.patch_mode(&mode).await?;
    }
    let mut settings = load_settings(&state.app_data_dir);
    settings.mode = mode;
    save_settings(&state.app_data_dir, &settings)?;
    refresh_tray(&app);
    let _ = app.emit("wisp://state-changed", ());
    Ok(settings)
}

#[tauri::command]
pub async fn fetch_subscription(url: String) -> Result<FetchedSubscription, String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err("Subscription URL must start with http:// or https://".to_string());
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent("mihomo/1.19 Wisp/0.1")
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

    let resp = client
        .get(trimmed)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch subscription: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Subscription server returned HTTP {}",
            resp.status()
        ));
    }

    let userinfo = resp
        .headers()
        .get("subscription-userinfo")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_userinfo_header);

    let filename = resp
        .headers()
        .get("content-disposition")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_filename_header);

    let home_url = resp
        .headers()
        .get("profile-web-page-url")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_home_url_header);

    let body = resp
        .text()
        .await
        .map_err(|e| format!("Failed to read subscription body: {e}"))?;

    Ok(FetchedSubscription {
        body,
        userinfo,
        filename,
        home_url,
    })
}

#[tauri::command]
pub fn list_profiles(state: State<AppState>) -> Vec<ProfileMeta> {
    load_profiles(&state.app_data_dir)
}

#[tauri::command]
pub fn save_profile_raw(
    state: State<AppState>,
    meta: ProfileMeta,
    raw_yaml: String,
) -> Result<Vec<ProfileMeta>, String> {
    validate_profile_id(&meta.id)?;
    let profiles_dir = state.app_data_dir.join("profiles");
    fs::create_dir_all(&profiles_dir).map_err(|e| format!("Failed to create profiles dir: {e}"))?;

    let yaml_path = profiles_dir.join(format!("{}.yaml", meta.id));
    fs::write(&yaml_path, raw_yaml).map_err(|e| format!("Failed to write profile YAML: {e}"))?;

    let mut profiles = load_profiles(&state.app_data_dir);
    if let Some(existing) = profiles.iter_mut().find(|p| p.id == meta.id) {
        *existing = meta;
    } else {
        profiles.insert(0, meta);
    }
    save_profiles(&state.app_data_dir, &profiles)?;
    Ok(profiles)
}

#[tauri::command]
pub fn read_profile_raw(state: State<AppState>, id: String) -> Result<String, String> {
    validate_profile_id(&id)?;
    let yaml_path = state
        .app_data_dir
        .join("profiles")
        .join(format!("{id}.yaml"));
    fs::read_to_string(&yaml_path).map_err(|e| format!("Failed to read profile {id}: {e}"))
}

#[tauri::command]
pub fn delete_profile(
    app: AppHandle,
    state: State<AppState>,
    id: String,
) -> Result<Vec<ProfileMeta>, String> {
    validate_profile_id(&id)?;
    let yaml_path = state
        .app_data_dir
        .join("profiles")
        .join(format!("{id}.yaml"));
    if yaml_path.exists() {
        let _ = fs::remove_file(&yaml_path);
    }

    let mut profiles = load_profiles(&state.app_data_dir);
    profiles.retain(|p| p.id != id);
    save_profiles(&state.app_data_dir, &profiles)?;

    let mut settings = load_settings(&state.app_data_dir);
    if settings.active_profile_id.as_deref() == Some(id.as_str()) {
        settings.active_profile_id = None;
        save_settings(&state.app_data_dir, &settings)?;
        refresh_tray(&app);
        let _ = app.emit("wisp://state-changed", ());
    }

    Ok(profiles)
}

#[tauri::command]
pub async fn write_runtime_config(
    app: AppHandle,
    state: State<'_, AppState>,
    yaml_content: String,
) -> Result<(), String> {
    fs::create_dir_all(&state.app_data_dir)
        .map_err(|e| format!("Failed to create app data dir: {e}"))?;
    let runtime_path = state.app_data_dir.join("runtime.yaml");
    fs::write(&runtime_path, yaml_content)
        .map_err(|e| format!("Failed to write runtime.yaml: {e}"))?;

    let settings = load_settings(&state.app_data_dir);
    if state.core.get_status().running {
        if state
            .core
            .reload_config(&state.app_data_dir, state.resource_dir.as_deref())
            .await
            .is_err()
        {
            state
                .core
                .restart(
                    &state.app_data_dir,
                    &settings,
                    state.resource_dir.as_deref(),
                )
                .await?;
        } else {
            state
                .core
                .refresh_runtime_conflicts(&state.app_data_dir, &settings)
                .await;
        }
    } else {
        let _ = state
            .core
            .start(
                &state.app_data_dir,
                &settings,
                state.resource_dir.as_deref(),
            )
            .await;
    }
    let tun_should_apply_dns = settings.tun_enabled && state.core.is_tun_active().await;
    let _ = apply_tun_dns(&state.app_data_dir, tun_should_apply_dns);
    refresh_tray(&app);
    Ok(())
}

#[tauri::command]
pub fn get_app_paths(state: State<AppState>) -> AppPaths {
    AppPaths {
        app_data_dir: state.app_data_dir.to_string_lossy().to_string(),
        runtime_config_path: state
            .app_data_dir
            .join("runtime.yaml")
            .to_string_lossy()
            .to_string(),
    }
}

#[tauri::command]
pub fn read_core_log(state: State<AppState>, max_lines: Option<usize>) -> Result<String, String> {
    let log_path = state.app_data_dir.join("mihomo.log");
    if !log_path.exists() {
        return Ok(String::new());
    }
    let content =
        fs::read_to_string(&log_path).map_err(|e| format!("Failed to read mihomo.log: {e}"))?;
    let limit = max_lines.unwrap_or(80).clamp(1, 500);
    let lines: Vec<&str> = content.lines().collect();
    let start = lines.len().saturating_sub(limit);
    Ok(lines[start..].join("\n"))
}

#[tauri::command]
pub fn check_tun_privilege(state: State<AppState>) -> TunPrivilegeStatus {
    let settings = load_settings(&state.app_data_dir);
    core_check_tun_privilege(settings.core_path.as_deref(), &state.app_data_dir)
}

#[tauri::command]
pub async fn grant_tun_privilege(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TunPrivilegeStatus, String> {
    let mut settings = load_settings(&state.app_data_dir);
    let status = core_grant_tun_privilege(settings.core_path.as_deref(), &state.app_data_dir)?;
    if status.authorized {
        settings.core_path = status.binary_path.clone();
        save_settings(&state.app_data_dir, &settings)?;
        if state.core.get_status().running {
            let _ = state
                .core
                .restart(
                    &state.app_data_dir,
                    &settings,
                    state.resource_dir.as_deref(),
                )
                .await;
        }
        refresh_tray(&app);
        let _ = app.emit("wisp://state-changed", ());
    }
    Ok(status)
}

#[tauri::command]
pub async fn revoke_tun_privilege(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TunPrivilegeStatus, String> {
    let mut settings = load_settings(&state.app_data_dir);
    if settings.tun_enabled {
        if state.core.get_status().running {
            let _ = state
                .core
                .patch_configs(serde_json::json!({ "tun": { "enable": false } }))
                .await;
        }
        settings.tun_enabled = false;
        save_settings(&state.app_data_dir, &settings)?;
    }
    let _ = apply_tun_dns(&state.app_data_dir, false);
    let status = core_revoke_tun_privilege(settings.core_path.as_deref(), &state.app_data_dir)?;
    refresh_tray(&app);
    let _ = app.emit("wisp://state-changed", ());
    Ok(status)
}

#[tauri::command]
pub async fn set_tun_enabled(
    app: AppHandle,
    state: State<'_, AppState>,
    enable: bool,
) -> Result<WispSettings, String> {
    let mut settings = load_settings(&state.app_data_dir);
    if enable {
        let priv_status =
            core_check_tun_privilege(settings.core_path.as_deref(), &state.app_data_dir);
        if !priv_status.authorized {
            return Err("TUN_PERMISSION_REQUIRED".to_string());
        }
    }

    settings.tun_enabled = enable;
    save_settings(&state.app_data_dir, &settings)?;

    if state.core.get_status().running {
        let patch = if enable {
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
            state
                .core
                .restart(
                    &state.app_data_dir,
                    &settings,
                    state.resource_dir.as_deref(),
                )
                .await?;
        }

        if enable {
            tokio::time::sleep(Duration::from_millis(250)).await;
            let cfg = state.core.api_request("GET", "/configs", None).await.ok();
            let tun_obj = cfg.as_ref().and_then(|c| c.get("tun"));
            let actual_tun = tun_obj
                .and_then(|t| t.get("enable"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let actual_device = tun_obj
                .and_then(|t| t.get("device"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if !actual_tun || actual_device.is_empty() {
                settings.tun_enabled = false;
                let _ = save_settings(&state.app_data_dir, &settings);
                let _ = apply_tun_dns(&state.app_data_dir, false);
                state
                    .core
                    .refresh_runtime_conflicts(&state.app_data_dir, &settings)
                    .await;
                refresh_tray(&app);
                let _ = app.emit("wisp://state-changed", ());
                let mut msg = String::from(
                    "TUN 虚拟网卡启动失败（请先关闭 Clash Verge 等其他代理软件的服务/TUN，并确认已授予管理员权限）",
                );
                if let Some(log_err) = read_last_mihomo_error(&state.app_data_dir) {
                    msg.push_str(&format!("：{log_err}"));
                }
                return Err(msg);
            }
            let _ = apply_tun_dns(&state.app_data_dir, true);
        } else {
            let _ = apply_tun_dns(&state.app_data_dir, false);
        }
        state
            .core
            .refresh_runtime_conflicts(&state.app_data_dir, &settings)
            .await;
    } else if !enable {
        let _ = apply_tun_dns(&state.app_data_dir, false);
    }

    refresh_tray(&app);
    let _ = app.emit("wisp://state-changed", ());
    Ok(settings)
}

fn validate_patch_values(patch: &serde_json::Value) -> Result<(), String> {
    if let Some(obj) = patch.as_object() {
        if let Some(mode) = obj.get("mode").and_then(|v| v.as_str()) {
            if !matches!(mode, "rule" | "global" | "direct") {
                return Err(format!("不支持的路由模式: {mode}"));
            }
        }
        if let Some(level) = obj.get("log-level").and_then(|v| v.as_str()) {
            if !matches!(level, "silent" | "error" | "warning" | "info" | "debug") {
                return Err(format!("不支持的日志级别: {level}"));
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn patch_runtime_config(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: serde_json::Value,
) -> Result<WispSettings, String> {
    validate_patch_values(&patch)?;
    if state.core.get_status().running {
        state.core.patch_configs(patch.clone()).await?;
    }
    let mut settings = load_settings(&state.app_data_dir);
    if let Some(obj) = patch.as_object() {
        if let Some(v) = obj.get("ipv6").and_then(|v| v.as_bool()) {
            settings.ipv6 = v;
        }
        if let Some(v) = obj.get("allow-lan").and_then(|v| v.as_bool()) {
            settings.allow_lan = v;
        }
        if let Some(v) = obj.get("log-level").and_then(|v| v.as_str()) {
            settings.log_level = v.to_string();
        }
        if let Some(v) = obj.get("mode").and_then(|v| v.as_str()) {
            settings.mode = v.to_string();
        }
        if let Some(tun) = obj.get("tun").and_then(|v| v.as_object()) {
            if let Some(v) = tun.get("enable").and_then(|v| v.as_bool()) {
                settings.tun_enabled = v;
            }
        }
    }
    save_settings(&state.app_data_dir, &settings)?;
    refresh_tray(&app);
    let _ = app.emit("wisp://state-changed", ());
    Ok(settings)
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err("仅支持打开 http:// 或 https:// 链接".to_string());
    }

    #[cfg(target_os = "macos")]
    let status = Command::new("open").arg(trimmed).status();
    #[cfg(target_os = "windows")]
    let status = Command::new("cmd")
        .args(["/C", "start", "", trimmed])
        .status();
    #[cfg(all(unix, not(target_os = "macos")))]
    let status = Command::new("xdg-open").arg(trimmed).status();

    let status = status.map_err(|e| format!("打开外部浏览器失败: {e}"))?;
    if !status.success() {
        return Err("系统未能成功打开链接".to_string());
    }
    Ok(())
}

#[tauri::command]
pub async fn check_connectivity(
    state: State<'_, AppState>,
    targets: Vec<ConnectivityTarget>,
) -> Result<ConnectivityReport, String> {
    let settings = load_settings(&state.app_data_dir);
    let via_proxy = state.core.get_status().running;

    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .user_agent("Wisp/0.1");

    if via_proxy {
        let proxy_url = format!("http://127.0.0.1:{}", settings.mixed_port);
        let proxy = reqwest::Proxy::all(&proxy_url)
            .map_err(|e| format!("Failed to configure proxy client: {e}"))?;
        builder = builder.proxy(proxy);
    }

    let client = builder
        .build()
        .map_err(|e| format!("Failed to initialize connectivity client: {e}"))?;

    let ip_client = client.clone();
    let ip_task = tokio::spawn(async move {
        let resp = ip_client
            .get("https://api.ipify.org?format=json")
            .send()
            .await
            .ok()?;
        let json = resp.json::<serde_json::Value>().await.ok()?;
        json.get("ip").and_then(|v| v.as_str()).map(String::from)
    });

    let mut handles = Vec::with_capacity(targets.len());
    for target in targets {
        let c = client.clone();
        handles.push(tokio::spawn(async move {
            let start = Instant::now();
            match c.get(&target.url).send().await {
                Ok(resp) => {
                    let status = resp.status().as_u16();
                    ConnectivityResult {
                        name: target.name,
                        url: target.url,
                        ok: resp.status().is_success() || resp.status().is_redirection(),
                        latency_ms: Some(start.elapsed().as_millis() as u64),
                        status: Some(status),
                        error: None,
                    }
                }
                Err(err) => ConnectivityResult {
                    name: target.name,
                    url: target.url,
                    ok: false,
                    latency_ms: None,
                    status: None,
                    error: Some(err.to_string()),
                },
            }
        }));
    }

    let mut results = Vec::with_capacity(handles.len());
    for handle in handles {
        if let Ok(res) = handle.await {
            results.push(res);
        }
    }
    let exit_ip = ip_task.await.ok().flatten();

    Ok(ConnectivityReport {
        exit_ip,
        via_proxy,
        results,
    })
}

#[tauri::command]
pub fn set_auto_launch(
    app: AppHandle,
    state: State<AppState>,
    enable: bool,
) -> Result<WispSettings, String> {
    let mut settings = load_settings(&state.app_data_dir);
    apply_auto_launch(enable, settings.silent_start)?;
    settings.auto_launch = enable;
    save_settings(&state.app_data_dir, &settings)?;
    refresh_tray(&app);
    let _ = app.emit("wisp://state-changed", ());
    Ok(settings)
}

#[tauri::command]
pub fn set_silent_start(
    app: AppHandle,
    state: State<AppState>,
    enable: bool,
) -> Result<WispSettings, String> {
    let mut settings = load_settings(&state.app_data_dir);
    if settings.auto_launch {
        apply_auto_launch(true, enable)?;
    }
    settings.silent_start = enable;
    save_settings(&state.app_data_dir, &settings)?;
    refresh_tray(&app);
    let _ = app.emit("wisp://state-changed", ());
    Ok(settings)
}

#[tauri::command]
pub fn enter_lightweight_mode(app: AppHandle) {
    crate::enter_lightweight_mode(&app, true);
}

#[tauri::command]
pub fn set_auto_lightweight(
    app: AppHandle,
    state: State<AppState>,
    enable: bool,
    delay_mins: Option<u32>,
) -> Result<WispSettings, String> {
    if let Some(mins) = delay_mins {
        if !(1..=1440).contains(&mins) {
            return Err("自动进入轻量模式延迟必须在 1 到 1440 分钟之间".to_string());
        }
    }
    let mut settings = load_settings(&state.app_data_dir);
    settings.auto_lightweight_mode = enable;
    if let Some(mins) = delay_mins {
        settings.auto_lightweight_delay_mins = mins;
    }
    if !enable {
        state.idle_lightweight.cancel();
    }
    save_settings(&state.app_data_dir, &settings)?;
    refresh_tray(&app);
    let _ = app.emit("wisp://state-changed", ());
    Ok(settings)
}

#[tauri::command]
pub async fn check_core_release(state: State<'_, AppState>) -> Result<CoreReleaseInfo, String> {
    let settings = load_settings(&state.app_data_dir);
    let release_api = "https://api.github.com/repos/MetaCubeX/mihomo/releases/latest";

    let mut clients: Vec<reqwest::Client> = Vec::new();
    if state.core.get_status().running {
        if let Ok(proxy) = reqwest::Proxy::all(format!("http://127.0.0.1:{}", settings.mixed_port))
        {
            if let Ok(proxied) = reqwest::Client::builder()
                .timeout(Duration::from_secs(8))
                .user_agent("Wisp/0.1")
                .proxy(proxy)
                .build()
            {
                clients.push(proxied);
            }
        }
    }
    if let Ok(direct) = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("Wisp/0.1")
        .build()
    {
        clients.push(direct);
    }

    let mut last_err = String::from("未能初始化请求客户端");
    for client in clients {
        match client.get(release_api).send().await {
            Ok(resp) if resp.status().is_success() => {
                let json = resp
                    .json::<serde_json::Value>()
                    .await
                    .map_err(|e| format!("解析内核版本响应失败: {e}"))?;
                let latest_version = json
                    .get("tag_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                let release_url = json
                    .get("html_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("https://github.com/MetaCubeX/mihomo/releases/latest")
                    .to_string();
                let published_at = json
                    .get("published_at")
                    .and_then(|v| v.as_str())
                    .map(String::from);

                if latest_version.is_empty() {
                    return Err("未在 GitHub Release 中找到版本号".to_string());
                }
                return Ok(CoreReleaseInfo {
                    latest_version,
                    release_url,
                    published_at,
                });
            }
            Ok(resp) => {
                last_err = format!("GitHub Release 返回 HTTP {}", resp.status());
            }
            Err(e) => {
                last_err = format!("请求内核最新版本失败: {e}");
            }
        }
    }

    Err(last_err)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendSecretRecord {
    pub id: String,
    pub secret: String,
}

fn backend_secrets_path(app_data_dir: &std::path::Path) -> std::path::PathBuf {
    app_data_dir.join("backend-secrets.json")
}

#[tauri::command]
pub fn load_backend_secrets(state: State<AppState>) -> Result<Vec<BackendSecretRecord>, String> {
    let path = backend_secrets_path(&state.app_data_dir);
    match fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str(&raw).map_err(|err| format!("解析后端密钥失败: {err}")),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(err) => Err(format!("读取后端密钥失败: {err}")),
    }
}

#[tauri::command]
pub fn save_backend_secrets(
    state: State<AppState>,
    secrets: Vec<BackendSecretRecord>,
) -> Result<(), String> {
    fs::create_dir_all(&state.app_data_dir).map_err(|err| format!("创建数据目录失败: {err}"))?;
    let path = backend_secrets_path(&state.app_data_dir);
    let json =
        serde_json::to_string(&secrets).map_err(|err| format!("序列化后端密钥失败: {err}"))?;
    fs::write(&path, json).map_err(|err| format!("写入后端密钥失败: {err}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_path_traversal_and_invalid_profile_ids() {
        assert!(validate_profile_id("a1b2c3d4").is_ok());
        assert!(validate_profile_id("my_profile-01").is_ok());
        assert!(validate_profile_id("").is_err());
        assert!(validate_profile_id("../etc/passwd").is_err());
        assert!(validate_profile_id("sub/dir").is_err());
        assert!(validate_profile_id("bad.id").is_err());
    }

    #[test]
    fn validates_settings_payload_bounds_and_enums() {
        let valid = UpdateSettingsPayload {
            mixed_port: 17890,
            allow_lan: false,
            mode: "rule".to_string(),
            log_level: "warning".to_string(),
            system_proxy: false,
            core_path: None,
            active_profile_id: None,
            tun_enabled: false,
            tun_stack: "mixed".to_string(),
            tun_auto_route: true,
            tun_auto_detect_interface: true,
            tun_strict_route: false,
            tun_mtu: 9000,
            ipv6: false,
            auto_update_interval_mins: 0,
            auto_launch: false,
            silent_start: false,
            auto_lightweight_mode: false,
            auto_lightweight_delay_mins: 10,
        };
        assert!(validate_settings_payload(&valid).is_ok());

        let mut bad_port = valid.clone();
        bad_port.mixed_port = 80;
        assert!(validate_settings_payload(&bad_port).is_err());

        let mut bad_mtu = valid.clone();
        bad_mtu.tun_mtu = 500;
        assert!(validate_settings_payload(&bad_mtu).is_err());

        let mut bad_delay_zero = valid.clone();
        bad_delay_zero.auto_lightweight_delay_mins = 0;
        assert!(validate_settings_payload(&bad_delay_zero).is_err());

        let mut bad_delay_max = valid.clone();
        bad_delay_max.auto_lightweight_delay_mins = 1441;
        assert!(validate_settings_payload(&bad_delay_max).is_err());

        let mut bad_stack = valid;
        bad_stack.tun_stack = "unknown".to_string();
        assert!(validate_settings_payload(&bad_stack).is_err());
    }

    #[test]
    fn parses_subscription_headers_cleanly() {
        let info = parse_userinfo_header("upload=100; download=200; total=1000; expire=1900000000")
            .expect("should parse");
        assert_eq!(info.upload, 100);
        assert_eq!(info.download, 200);
        assert_eq!(info.total, 1000);
        assert_eq!(info.expire, Some(1900000000));

        assert_eq!(
            parse_filename_header("attachment; filename=\"Wisp Sub.yaml\""),
            Some("Wisp Sub.yaml".to_string())
        );

        assert_eq!(
            parse_home_url_header("https://example.com/dashboard"),
            Some("https://example.com/dashboard".to_string())
        );
        assert_eq!(
            parse_home_url_header("  http://panel.example.com  "),
            Some("http://panel.example.com".to_string())
        );
        assert_eq!(parse_home_url_header(""), None);
        assert_eq!(parse_home_url_header("   "), None);
        assert_eq!(parse_home_url_header("javascript:alert(1)"), None);
        assert_eq!(parse_home_url_header("https://"), None);
        assert_eq!(parse_home_url_header("https:///path"), None);
        assert_eq!(parse_home_url_header("https://example.com/a b"), None);
    }

    #[test]
    fn validates_runtime_patch_mode_and_log_level() {
        assert!(validate_patch_values(&serde_json::json!({
            "mode": "global",
            "log-level": "debug",
            "ipv6": true
        }))
        .is_ok());

        assert!(validate_patch_values(&serde_json::json!({ "mode": "invalid" })).is_err());
        assert!(validate_patch_values(&serde_json::json!({ "log-level": "trace" })).is_err());
    }
}
