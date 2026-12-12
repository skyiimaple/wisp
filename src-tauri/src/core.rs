use rand::Rng;
use serde::Serialize;
use std::fs::{self, File};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use crate::settings::WispSettings;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreStatus {
    pub running: bool,
    pub port: u16,
    pub secret: String,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TunPrivilegeStatus {
    pub supported: bool,
    pub authorized: bool,
    pub binary_path: Option<String>,
    pub message: String,
}

#[derive(Default)]
struct CoreState {
    child: Option<Child>,
    port: u16,
    secret: String,
    binary_path: Option<PathBuf>,
    version: Option<String>,
    last_error: Option<String>,
}

pub struct CoreManager {
    state: Mutex<CoreState>,
    client: reqwest::Client,
}

impl CoreManager {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            state: Mutex::new(CoreState::default()),
            client,
        }
    }

    pub fn get_status(&self) -> CoreStatus {
        let mut guard = self.state.lock().expect("core state poisoned");
        let running = refresh_child_alive(&mut guard);
        CoreStatus {
            running,
            port: guard.port,
            secret: guard.secret.clone(),
            binary_path: guard
                .binary_path
                .as_ref()
                .map(|p| p.to_string_lossy().to_string()),
            version: guard.version.clone(),
            last_error: guard.last_error.clone(),
        }
    }

    pub fn stop_sync(&self) -> bool {
        let mut guard = self.state.lock().expect("core state poisoned");
        let mut stopped = true;
        if let Some(mut child) = guard.child.take() {
            if child.kill().is_ok() {
                let _ = child.wait();
            } else if refresh_child_alive_inner(&mut child) {
                // Keep reference if kill failed (e.g. setuid root process under non-root UID)
                guard.child = Some(child);
                stopped = false;
            }
        }
        if stopped {
            guard.port = 0;
            guard.secret.clear();
            guard.version = None;
        }
        stopped
    }

    pub async fn is_tun_active(&self) -> bool {
        let Ok(cfg) = self.api_request("GET", "/configs", None).await else {
            return false;
        };
        let Some(tun_obj) = cfg.get("tun") else {
            return false;
        };
        let enabled = tun_obj
            .get("enable")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let has_device = tun_obj
            .get("device")
            .and_then(|v| v.as_str())
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        enabled && has_device
    }

    pub async fn shutdown_cleanly(&self, tun_enabled: bool) {
        if self.get_status().running {
            let payload = if tun_enabled {
                "mixed-port: 0\nport: 0\nsocks-port: 0\ndns:\n  enable: false\ntun:\n  enable: false\n"
            } else {
                "mixed-port: 0\nport: 0\nsocks-port: 0\ndns:\n  enable: false\n"
            };
            let force_body = serde_json::json!({ "payload": payload });
            if tokio::time::timeout(
                Duration::from_millis(1500),
                self.api_request("PUT", "/configs?force=true", Some(force_body)),
            )
            .await
            .is_err()
            {
                let patch = if tun_enabled {
                    serde_json::json!({
                        "tun": { "enable": false },
                        "mixed-port": 0,
                        "port": 0,
                        "socks-port": 0
                    })
                } else {
                    serde_json::json!({
                        "mixed-port": 0,
                        "port": 0,
                        "socks-port": 0
                    })
                };
                let _ =
                    tokio::time::timeout(Duration::from_secs(1), self.patch_configs(patch)).await;
            }
        }
        let _ = self.stop_sync();
    }

    pub async fn start(
        &self,
        app_data_dir: &Path,
        settings: &WispSettings,
        resource_dir: Option<&Path>,
    ) -> Result<CoreStatus, String> {
        let binary = match detect_mihomo_binary(settings.core_path.as_deref(), app_data_dir) {
            Some(path) => path,
            None => {
                let _ = self.stop_sync();
                let msg = "未找到内置或系统 Mihomo 内核，请检查安装包完整性或手动指定内核路径。"
                    .to_string();
                let mut guard = self.state.lock().expect("core state poisoned");
                guard.binary_path = None;
                guard.last_error = Some(msg.clone());
                return Err(msg);
            }
        };

        let stopped = self.stop_sync();
        if !stopped {
            // Existing setuid root child could not be killed by non-root UID: reuse & hot-reload if binary unchanged.
            let same_binary = {
                let guard = self.state.lock().expect("core state poisoned");
                guard.binary_path.as_ref() == Some(&binary)
            };
            if same_binary {
                let _ = ensure_default_runtime_config(app_data_dir, settings);
                let _ = self.reload_config(app_data_dir, resource_dir).await;
                let warning = self.inspect_runtime_conflicts(app_data_dir, settings).await;
                let mut guard = self.state.lock().expect("core state poisoned");
                guard.last_error = warning;
                drop(guard);
                return Ok(self.get_status());
            }
        }

        cleanup_stale_wisp_mihomo(app_data_dir);

        let runtime_path = ensure_default_runtime_config(app_data_dir, settings)?;
        ensure_geo_assets(app_data_dir, resource_dir);
        let port = allocate_free_port()?;
        let secret = generate_secret();

        let log_path = app_data_dir.join("mihomo.log");
        let log_file = File::create(&log_path)
            .map_err(|e| format!("Failed to create mihomo log file: {e}"))?;
        let log_err = log_file
            .try_clone()
            .map_err(|e| format!("Failed to clone mihomo log handle: {e}"))?;

        let mut cmd = Command::new(&binary);
        cmd.arg("-d")
            .arg(app_data_dir)
            .arg("-f")
            .arg(&runtime_path)
            .arg("-ext-ctl")
            .arg(format!("127.0.0.1:{port}"))
            .arg("-secret")
            .arg(&secret)
            .stdout(Stdio::from(log_file))
            .stderr(Stdio::from(log_err));

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let child = cmd.spawn().map_err(|e| {
            let msg = format!("Failed to spawn mihomo ({}): {e}", binary.display());
            let mut guard = self.state.lock().expect("core state poisoned");
            guard.binary_path = Some(binary.clone());
            guard.last_error = Some(msg.clone());
            msg
        })?;

        let pid_path = app_data_dir.join("mihomo.pid");
        let _ = fs::write(&pid_path, child.id().to_string());

        {
            let mut guard = self.state.lock().expect("core state poisoned");
            guard.child = Some(child);
            guard.port = port;
            guard.secret = secret.clone();
            guard.binary_path = Some(binary);
            guard.version = None;
            guard.last_error = None;
        }

        // Wait briefly for Mihomo REST API readiness so first UI query succeeds immediately.
        let version = self.wait_for_ready(app_data_dir, port, &secret).await;
        match version {
            Ok(ver) => {
                let conflict_warning = self.inspect_runtime_conflicts(app_data_dir, settings).await;
                let mut guard = self.state.lock().expect("core state poisoned");
                guard.version = Some(ver);
                guard.last_error = conflict_warning;
            }
            Err(err) => {
                let mut guard = self.state.lock().expect("core state poisoned");
                if !refresh_child_alive(&mut guard) {
                    guard.last_error = Some(err.clone());
                    return Err(err);
                }
                guard.last_error = Some(err);
            }
        }

        Ok(self.get_status())
    }

    async fn inspect_runtime_conflicts(
        &self,
        app_data_dir: &Path,
        settings: &WispSettings,
    ) -> Option<String> {
        let cfg = self.api_request("GET", "/configs", None).await.ok()?;
        let actual_mixed = cfg.get("mixed-port").and_then(|v| v.as_u64()).unwrap_or(0);
        let tun_obj = cfg.get("tun");
        let actual_tun = tun_obj
            .and_then(|t| t.get("enable"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let actual_tun_device = tun_obj
            .and_then(|t| t.get("device"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        let mut warnings: Vec<String> = Vec::new();
        if settings.mixed_port > 0 && actual_mixed == 0 {
            warnings.push(format!(
                "代理端口 {} 绑定失败（可能被 Clash Verge 等其他代理软件占用），请关闭冲突软件或在设置中更换混合端口（如 17890）。",
                settings.mixed_port
            ));
        }
        if settings.tun_enabled && (!actual_tun || actual_tun_device.is_empty()) {
            let mut detail = String::from(
                "TUN 虚拟网卡未能启动（请关闭 Clash Verge 服务/TUN 或重新授予管理员权限）。",
            );
            if let Some(log_err) = read_last_mihomo_error(app_data_dir) {
                detail.push_str(&format!(" 日志: {log_err}"));
            }
            warnings.push(detail);
        }

        if warnings.is_empty() {
            None
        } else {
            Some(warnings.join(" "))
        }
    }

    pub async fn refresh_runtime_conflicts(&self, app_data_dir: &Path, settings: &WispSettings) {
        let warning = self.inspect_runtime_conflicts(app_data_dir, settings).await;
        let mut guard = self.state.lock().expect("core state poisoned");
        guard.last_error = warning;
    }

    pub async fn restart(
        &self,
        app_data_dir: &Path,
        settings: &WispSettings,
        resource_dir: Option<&Path>,
    ) -> Result<CoreStatus, String> {
        self.start(app_data_dir, settings, resource_dir).await
    }

    pub async fn reload_config(
        &self,
        app_data_dir: &Path,
        resource_dir: Option<&Path>,
    ) -> Result<(), String> {
        let (port, secret, running) = self.connection_info();
        if !running {
            return Err("Mihomo core is not running".to_string());
        }
        ensure_geo_assets(app_data_dir, resource_dir);
        let runtime_path = app_data_dir.join("runtime.yaml");
        let url = format!("http://127.0.0.1:{port}/configs?force=true");
        let body = serde_json::json!({
            "path": runtime_path.to_string_lossy().to_string()
        });
        let resp = self
            .client
            .put(&url)
            .bearer_auth(&secret)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Failed to reload mihomo config: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Mihomo reload returned {status}: {text}"));
        }
        Ok(())
    }

    pub async fn patch_configs(&self, patch: serde_json::Value) -> Result<(), String> {
        let (port, secret, running) = self.connection_info();
        if !running {
            return Err("Mihomo core is not running".to_string());
        }
        let url = format!("http://127.0.0.1:{port}/configs");
        let resp = self
            .client
            .patch(&url)
            .bearer_auth(&secret)
            .json(&patch)
            .send()
            .await
            .map_err(|e| format!("Failed to update mihomo config: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Mihomo config patch returned {status}: {text}"));
        }
        Ok(())
    }

    pub async fn patch_mode(&self, mode: &str) -> Result<(), String> {
        self.patch_configs(serde_json::json!({ "mode": mode }))
            .await
    }

    /// Select an outbound node inside a Mihomo proxy group.
    pub async fn select_proxy(&self, group: &str, name: &str) -> Result<(), String> {
        let encoded_group = percent_encode_path_segment(group);
        self.api_request(
            "PUT",
            &format!("/proxies/{encoded_group}"),
            Some(serde_json::json!({ "name": name })),
        )
        .await?;
        Ok(())
    }

    pub async fn api_request(
        &self,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<serde_json::Value, String> {
        let (port, secret, running) = self.connection_info();
        if !running || port == 0 {
            return Err("Mihomo core is not running".to_string());
        }

        let normalized_path = if path.starts_with('/') {
            path.to_string()
        } else {
            format!("/{path}")
        };
        let url = format!("http://127.0.0.1:{port}{normalized_path}");
        let req_method = reqwest::Method::from_bytes(method.trim().to_ascii_uppercase().as_bytes())
            .map_err(|e| format!("Invalid HTTP method {method}: {e}"))?;

        let mut req = self
            .client
            .request(req_method, &url)
            .timeout(Duration::from_secs(15))
            .bearer_auth(&secret);

        if let Some(payload) = body {
            req = req.json(&payload);
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("Mihomo request failed: {e}"))?;

        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format!("Mihomo API {status}: {text}"));
        }

        if text.trim().is_empty() {
            return Ok(serde_json::Value::Null);
        }

        match serde_json::from_str(&text) {
            Ok(val) => Ok(val),
            Err(_) => Ok(serde_json::Value::String(text)),
        }
    }

    fn connection_info(&self) -> (u16, String, bool) {
        let mut guard = self.state.lock().expect("core state poisoned");
        let running = refresh_child_alive(&mut guard);
        (guard.port, guard.secret.clone(), running)
    }

    async fn wait_for_ready(
        &self,
        app_data_dir: &Path,
        port: u16,
        secret: &str,
    ) -> Result<String, String> {
        let url = format!("http://127.0.0.1:{port}/version");
        for _ in 0..30 {
            if let Ok(resp) = self.client.get(&url).bearer_auth(secret).send().await {
                if resp.status().is_success() {
                    if let Ok(json) = resp.json::<serde_json::Value>().await {
                        if let Some(ver) = json.get("version").and_then(|v| v.as_str()) {
                            return Ok(ver.to_string());
                        }
                    }
                    return Ok("unknown".to_string());
                }
            }
            if !self.is_alive() {
                let detail = read_last_mihomo_error(app_data_dir).unwrap_or_else(|| {
                    "Mihomo exited unexpectedly on startup. Check mihomo.log.".to_string()
                });
                return Err(detail);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        Err(read_last_mihomo_error(app_data_dir)
            .unwrap_or_else(|| "Timed out waiting for Mihomo controller API".to_string()))
    }

    fn is_alive(&self) -> bool {
        let mut guard = self.state.lock().expect("core state poisoned");
        refresh_child_alive(&mut guard)
    }
}

fn refresh_child_alive_inner(child: &mut Child) -> bool {
    matches!(child.try_wait(), Ok(None))
}

fn refresh_child_alive(state: &mut CoreState) -> bool {
    let Some(child) = state.child.as_mut() else {
        return false;
    };
    if refresh_child_alive_inner(child) {
        true
    } else {
        state.child = None;
        false
    }
}

fn cleanup_stale_wisp_mihomo(app_data_dir: &Path) {
    let pid_path = app_data_dir.join("mihomo.pid");
    if let Ok(pid_str) = fs::read_to_string(&pid_path) {
        let pid_trimmed = pid_str.trim();
        if !pid_trimmed.is_empty() && pid_trimmed.chars().all(|c| c.is_ascii_digit()) {
            #[cfg(unix)]
            {
                let _ = Command::new("kill").args(["-TERM", pid_trimmed]).status();
            }
            #[cfg(target_os = "windows")]
            {
                let _ = Command::new("taskkill")
                    .args(["/PID", pid_trimmed, "/F"])
                    .status();
            }
        }
        let _ = fs::remove_file(&pid_path);
    }

    #[cfg(unix)]
    {
        let marker = format!("-d {}", app_data_dir.to_string_lossy());
        if let Ok(out) = Command::new("pgrep").args(["-f", &marker]).output() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let mut killed_any = false;
            for line in stdout.lines() {
                let pid = line.trim();
                if !pid.is_empty()
                    && pid.chars().all(|c| c.is_ascii_digit())
                    && Command::new("kill").args(["-TERM", pid]).status().is_ok()
                {
                    killed_any = true;
                }
            }
            if killed_any {
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

pub fn generate_secret() -> String {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn allocate_free_port() -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Failed to allocate local controller port: {e}"))?;
    listener
        .local_addr()
        .map(|addr| addr.port())
        .map_err(|e| format!("Failed to inspect local controller port: {e}"))
}

fn is_valid_binary(path: &Path) -> bool {
    path.is_file()
}

pub fn detect_bundled_mihomo_binary() -> Option<PathBuf> {
    let bin_name = if cfg!(target_os = "windows") {
        "mihomo.exe"
    } else {
        "mihomo"
    };

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let sidecar = exe_dir.join(bin_name);
            if is_valid_binary(&sidecar) {
                return Some(sidecar);
            }
        }
    }

    #[cfg(debug_assertions)]
    {
        let target_triple_name = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            "mihomo-aarch64-apple-darwin"
        } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
            "mihomo-x86_64-apple-darwin"
        } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            "mihomo-x86_64-pc-windows-msvc.exe"
        } else {
            bin_name
        };
        let manifest_sidecar = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("binaries")
            .join(target_triple_name);
        if is_valid_binary(&manifest_sidecar) {
            return Some(manifest_sidecar);
        }
    }

    None
}

pub fn detect_mihomo_binary(custom_path: Option<&str>, app_data_dir: &Path) -> Option<PathBuf> {
    if let Some(custom) = custom_path.map(str::trim).filter(|s| !s.is_empty()) {
        let candidate = PathBuf::from(custom);
        if is_valid_binary(&candidate) {
            return Some(candidate);
        }
    }

    let bin_name = if cfg!(target_os = "windows") {
        "mihomo.exe"
    } else {
        "mihomo"
    };

    let local_bin = app_data_dir.join("bin").join(bin_name);
    if is_valid_binary(&local_bin) {
        return Some(local_bin);
    }

    if let Some(bundled) = detect_bundled_mihomo_binary() {
        return Some(bundled);
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(bin_name);
            if is_valid_binary(&candidate) {
                return Some(candidate);
            }
        }
    }

    #[cfg(target_os = "macos")]
    let fallbacks = [
        "/opt/homebrew/bin/mihomo",
        "/usr/local/bin/mihomo",
        "/Applications/Clash Verge.app/Contents/MacOS/verge-mihomo",
    ];
    #[cfg(target_os = "linux")]
    let fallbacks = ["/usr/local/bin/mihomo", "/usr/bin/mihomo"];
    #[cfg(target_os = "windows")]
    let fallbacks: [&str; 0] = [];

    for path_str in fallbacks {
        let candidate = PathBuf::from(path_str);
        if is_valid_binary(&candidate) {
            return Some(candidate);
        }
    }

    None
}

pub fn ensure_geo_assets(app_data_dir: &Path, resource_dir: Option<&Path>) {
    let target = app_data_dir.join("Country.mmdb");
    if !target.exists() {
        let mut copied_bundled = false;
        if let Some(res_dir) = resource_dir {
            let bundled_candidates = [
                res_dir.join("resources").join("Country.mmdb"),
                res_dir.join("Country.mmdb"),
            ];
            for src in bundled_candidates {
                if src.is_file() && fs::copy(&src, &target).is_ok() {
                    copied_bundled = true;
                    break;
                }
            }
        }

        #[cfg(debug_assertions)]
        if !copied_bundled {
            let dev_geo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("resources")
                .join("Country.mmdb");
            if dev_geo.is_file() {
                let _ = fs::copy(&dev_geo, &target);
                copied_bundled = true;
            }
        }

        if !copied_bundled {
            #[cfg(target_os = "macos")]
            let candidates = [
                "/Applications/Clash Verge.app/Contents/Resources/resources/Country.mmdb",
                "/opt/homebrew/share/mihomo/Country.mmdb",
                "/usr/local/share/mihomo/Country.mmdb",
            ];
            #[cfg(target_os = "linux")]
            let candidates = [
                "/usr/local/share/mihomo/Country.mmdb",
                "/usr/share/mihomo/Country.mmdb",
            ];
            #[cfg(target_os = "windows")]
            let candidates: [&str; 0] = [];

            for candidate in candidates {
                let src = Path::new(candidate);
                if src.is_file() {
                    #[cfg(unix)]
                    {
                        let _ = std::os::unix::fs::symlink(src, &target);
                    }
                    #[cfg(not(unix))]
                    {
                        let _ = fs::copy(src, &target);
                    }
                    break;
                }
            }
        }
    }

    if target.exists() {
        let metadb = app_data_dir.join("geoip.metadb");
        if metadb.exists() {
            let _ = fs::remove_file(&metadb);
        }
    }
}

pub fn read_last_mihomo_error(app_data_dir: &Path) -> Option<String> {
    let log_path = app_data_dir.join("mihomo.log");
    let raw = fs::read_to_string(&log_path).ok()?;
    for line in raw.lines().rev() {
        if line.contains("level=fatal") || line.contains("level=error") {
            if let Some((_, msg_part)) = line.split_once("msg=\"") {
                return Some(msg_part.trim_end_matches('"').to_string());
            }
            return Some(line.to_string());
        }
    }
    None
}

pub fn ensure_default_runtime_config(
    app_data_dir: &Path,
    settings: &WispSettings,
) -> Result<PathBuf, String> {
    fs::create_dir_all(app_data_dir).map_err(|e| format!("Failed to create app data dir: {e}"))?;
    let runtime_path = app_data_dir.join("runtime.yaml");
    if !runtime_path.exists() {
        let content = build_minimal_runtime_yaml(settings);
        fs::write(&runtime_path, content)
            .map_err(|e| format!("Failed to write default runtime.yaml: {e}"))?;
    }
    Ok(runtime_path)
}

pub fn build_minimal_runtime_yaml(settings: &WispSettings) -> String {
    let mut base = format!(
        "mixed-port: {}\nallow-lan: {}\nmode: {}\nlog-level: {}\nipv6: {}\ngeodata-mode: false\n",
        settings.mixed_port, settings.allow_lan, settings.mode, settings.log_level, settings.ipv6
    );
    if settings.tun_enabled {
        let stack = match settings.tun_stack.as_str() {
            "system" | "gvisor" | "mixed" => settings.tun_stack.as_str(),
            _ => "gvisor",
        };
        base.push_str(&format!(
            "dns:\n  enable: true\n  ipv6: {}\n  enhanced-mode: fake-ip\n  fake-ip-range: 198.18.0.1/16\n  nameserver:\n    - 223.5.5.5\n    - 119.29.29.29\n",
            settings.ipv6
        ));
        base.push_str(&format!(
            "tun:\n  enable: true\n  stack: {}\n  auto-route: {}\n  auto-detect-interface: {}\n  strict-route: {}\n  endpoint-independent-nat: true\n  mtu: {}\n  dns-hijack:\n    - any:53\n    - tcp://any:53\n",
            stack,
            settings.tun_auto_route,
            settings.tun_auto_detect_interface,
            settings.tun_strict_route,
            settings.tun_mtu
        ));
    }
    base.push_str("rules:\n  - MATCH,DIRECT\n");
    base
}

fn escape_single_quotes(input: &str) -> String {
    input.replace('\'', "'\\''")
}

#[cfg(unix)]
fn is_binary_tun_authorized(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    #[cfg(target_os = "macos")]
    {
        meta.uid() == 0 && (meta.mode() & 0o4000) != 0
    }
    #[cfg(not(target_os = "macos"))]
    {
        (meta.uid() == 0 && (meta.mode() & 0o4000) != 0)
            || Command::new("getcap")
                .arg(path)
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).contains("cap_net_admin"))
                .unwrap_or(false)
    }
}

pub fn check_tun_privilege(custom_path: Option<&str>, app_data_dir: &Path) -> TunPrivilegeStatus {
    let binary = detect_mihomo_binary(custom_path, app_data_dir);
    let Some(bin_path) = binary else {
        return TunPrivilegeStatus {
            supported: true,
            authorized: false,
            binary_path: None,
            message: "未找到内置或系统 Mihomo 内核二进制文件，请手动指定内核路径。".to_string(),
        };
    };

    let bin_str = bin_path.to_string_lossy().to_string();

    #[cfg(unix)]
    {
        let authorized = is_binary_tun_authorized(&bin_path);
        let message = if authorized {
            "已完成 TUN 权限授权，可直接开启虚拟网卡。".to_string()
        } else {
            "开启 TUN 虚拟网卡需要一次管理员授权，将内置副本设置为可创建虚拟网卡。".to_string()
        };
        TunPrivilegeStatus {
            supported: true,
            authorized,
            binary_path: Some(bin_str),
            message,
        }
    }

    #[cfg(not(unix))]
    {
        TunPrivilegeStatus {
            supported: true,
            authorized: true,
            binary_path: Some(bin_str),
            message: "Windows 下若开启 TUN 失败，请以管理员身份运行 Wisp。".to_string(),
        }
    }
}

fn prepare_local_mihomo_copy(
    custom_path: Option<&str>,
    app_data_dir: &Path,
) -> Result<PathBuf, String> {
    let source = detect_mihomo_binary(custom_path, app_data_dir)
        .ok_or_else(|| "未找到 Mihomo 内核二进制文件，请先在设置中配置内核路径。".to_string())?;

    let bin_name = if cfg!(target_os = "windows") {
        "mihomo.exe"
    } else {
        "mihomo"
    };
    let local_dir = app_data_dir.join("bin");
    fs::create_dir_all(&local_dir).map_err(|e| format!("Failed to create bin dir: {e}"))?;
    let local_bin = local_dir.join(bin_name);

    if source != local_bin {
        if local_bin.exists() {
            let _ = fs::remove_file(&local_bin);
        }
        fs::copy(&source, &local_bin)
            .map_err(|e| format!("复制 Mihomo 内核到应用目录失败: {e}"))?;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&local_bin, fs::Permissions::from_mode(0o755));
    }

    Ok(local_bin)
}

pub fn grant_tun_privilege(
    custom_path: Option<&str>,
    app_data_dir: &Path,
) -> Result<TunPrivilegeStatus, String> {
    let local_bin = prepare_local_mihomo_copy(custom_path, app_data_dir)?;
    let bin_str = local_bin.to_string_lossy().to_string();

    #[cfg(target_os = "macos")]
    {
        let escaped = escape_single_quotes(&bin_str);
        let shell_cmd = format!("chown root:admin '{escaped}' && chmod 4755 '{escaped}'");
        let script_arg = shell_cmd.replace('\\', "\\\\").replace('"', "\\\"");
        let apple_script =
            format!("do shell script \"{script_arg}\" with administrator privileges");
        let output = Command::new("osascript")
            .arg("-e")
            .arg(&apple_script)
            .output()
            .map_err(|e| format!("调用 macOS 管理员授权弹窗失败: {e}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if stderr.is_empty() {
                "管理员授权已取消或失败".to_string()
            } else {
                format!("TUN 授权失败：{stderr}")
            });
        }
    }

    #[cfg(target_os = "linux")]
    {
        let output = Command::new("pkexec")
            .arg("setcap")
            .arg("cap_net_admin,cap_net_bind_service=+ep")
            .arg(&local_bin)
            .output()
            .map_err(|e| format!("调用 pkexec 授权失败: {e}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(format!("Linux TUN 授权失败：{stderr}"));
        }
    }

    let _ = escape_single_quotes(&bin_str);
    Ok(check_tun_privilege(Some(&bin_str), app_data_dir))
}

pub fn revoke_tun_privilege(
    custom_path: Option<&str>,
    app_data_dir: &Path,
) -> Result<TunPrivilegeStatus, String> {
    let Some(bin_path) = detect_mihomo_binary(custom_path, app_data_dir) else {
        return Ok(check_tun_privilege(custom_path, app_data_dir));
    };
    let bin_str = bin_path.to_string_lossy().to_string();

    #[cfg(target_os = "macos")]
    {
        if is_binary_tun_authorized(&bin_path) {
            let escaped = escape_single_quotes(&bin_str);
            let shell_cmd = format!("chmod 0755 '{escaped}'");
            let script_arg = shell_cmd.replace('\\', "\\\\").replace('"', "\\\"");
            let apple_script =
                format!("do shell script \"{script_arg}\" with administrator privileges");
            let output = Command::new("osascript")
                .arg("-e")
                .arg(&apple_script)
                .output()
                .map_err(|e| format!("撤销 macOS TUN 授权失败: {e}"))?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                return Err(format!("撤销授权失败：{stderr}"));
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("pkexec")
            .arg("setcap")
            .arg("-r")
            .arg(&bin_path)
            .output();
    }

    let _ = escape_single_quotes(&bin_str);
    Ok(check_tun_privilege(Some(&bin_str), app_data_dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_is_32_hex_chars() {
        let s = generate_secret();
        assert_eq!(s.len(), 32);
        assert!(s.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn minimal_runtime_config_contains_settings() {
        let settings = WispSettings::default();
        let yaml = build_minimal_runtime_yaml(&settings);
        assert!(yaml.contains("mixed-port: 17890"));
        assert!(yaml.contains("mode: rule"));
        assert!(yaml.contains("ipv6: false"));
        assert!(yaml.contains("geodata-mode: false"));
        assert!(yaml.contains("MATCH,DIRECT"));
        assert!(!yaml.contains("\ntun:"));
    }

    #[test]
    fn minimal_runtime_config_injects_tun_and_dns_when_enabled() {
        let settings = WispSettings {
            tun_enabled: true,
            tun_stack: "gvisor".to_string(),
            ipv6: true,
            ..Default::default()
        };
        let yaml = build_minimal_runtime_yaml(&settings);
        assert!(yaml.contains("ipv6: true"));
        assert!(yaml.contains("dns:\n  enable: true"));
        assert!(!yaml.contains("sniffer:"));
        assert!(yaml.contains("tun:\n  enable: true"));
        assert!(yaml.contains("tcp://any:53"));
        assert!(yaml.contains("stack: gvisor"));
    }

    #[test]
    fn detect_prefers_custom_path_and_local_bin() {
        let tmp = std::env::temp_dir().join(format!("wisp-test-{}", generate_secret()));
        let bin_dir = tmp.join("bin");
        fs::create_dir_all(&bin_dir).unwrap();

        let bin_name = if cfg!(target_os = "windows") {
            "mihomo.exe"
        } else {
            "mihomo"
        };
        let local_bin = bin_dir.join(bin_name);
        fs::write(&local_bin, b"stub").unwrap();

        let custom_bin = tmp.join("custom-mihomo");
        fs::write(&custom_bin, b"stub").unwrap();

        let detected_custom = detect_mihomo_binary(custom_bin.to_str(), &tmp);
        assert_eq!(detected_custom, Some(custom_bin));

        let detected_local = detect_mihomo_binary(Some("/nonexistent/wisp-bin"), &tmp);
        assert_eq!(detected_local, Some(local_bin));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ensure_geo_assets_copies_from_bundled_resource_dir() {
        let tmp = std::env::temp_dir().join(format!("wisp-geo-test-{}", generate_secret()));
        let app_data = tmp.join("app_data");
        let res_dir = tmp.join("res");
        let nested_res = res_dir.join("resources");
        fs::create_dir_all(&app_data).unwrap();
        fs::create_dir_all(&nested_res).unwrap();

        let bundled_geo = nested_res.join("Country.mmdb");
        fs::write(&bundled_geo, b"mock-mmdb-data").unwrap();

        ensure_geo_assets(&app_data, Some(&res_dir));

        let copied = app_data.join("Country.mmdb");
        assert!(copied.is_file());
        assert_eq!(fs::read(&copied).unwrap(), b"mock-mmdb-data");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn detects_bundled_sidecar_in_debug_builds_when_present() {
        let bundled = detect_bundled_mihomo_binary();
        if cfg!(all(target_os = "macos", target_arch = "aarch64"))
            || cfg!(all(target_os = "windows", target_arch = "x86_64"))
        {
            assert!(
                bundled.is_some(),
                "expected bundled sidecar binary on target platform"
            );
        }
    }
}

/// Percent-encode a single URL path segment (RFC 3986 unreserved characters preserved).
pub fn percent_encode_path_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~') {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

#[cfg(test)]
mod encode_tests {
    use super::percent_encode_path_segment;

    #[test]
    fn encodes_ascii_spaces_slashes_cjk_and_emoji_in_path_segments() {
        assert_eq!(percent_encode_path_segment("GLOBAL"), "GLOBAL");
        assert_eq!(percent_encode_path_segment("a-b_c.d~1"), "a-b_c.d~1");
        assert_eq!(
            percent_encode_path_segment("Proxy Group/1"),
            "Proxy%20Group%2F1"
        );
        assert_eq!(
            percent_encode_path_segment("节点选择🇺🇸"),
            "%E8%8A%82%E7%82%B9%E9%80%89%E6%8B%A9%F0%9F%87%BA%F0%9F%87%B8"
        );
    }
}
