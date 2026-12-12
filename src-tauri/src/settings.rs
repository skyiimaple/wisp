use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const CURRENT_CONFIG_VERSION: u8 = 2;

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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WispSettings {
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
    #[serde(default)]
    pub config_version: u8,
}

impl Default for WispSettings {
    fn default() -> Self {
        Self {
            mixed_port: 17890,
            allow_lan: false,
            mode: "rule".to_string(),
            log_level: "warning".to_string(),
            system_proxy: false,
            core_path: None,
            active_profile_id: None,
            tun_enabled: false,
            tun_stack: default_tun_stack(),
            tun_auto_route: true,
            tun_auto_detect_interface: true,
            tun_strict_route: false,
            tun_mtu: default_tun_mtu(),
            ipv6: false,
            auto_update_interval_mins: 0,
            auto_launch: false,
            silent_start: false,
            auto_lightweight_mode: false,
            auto_lightweight_delay_mins: default_auto_lightweight_delay_mins(),
            config_version: CURRENT_CONFIG_VERSION,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionUserInfo {
    pub upload: u64,
    pub download: u64,
    pub total: u64,
    pub expire: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileMeta {
    pub id: String,
    pub name: String,
    pub url: Option<String>,
    #[serde(default)]
    pub home_url: Option<String>,
    pub updated_at: u64,
    pub userinfo: Option<SubscriptionUserInfo>,
}

pub fn load_settings(app_data_dir: &Path) -> WispSettings {
    let path = app_data_dir.join("settings.json");
    match fs::read_to_string(&path) {
        Ok(raw) => {
            let mut settings: WispSettings = match serde_json::from_str(&raw) {
                Ok(parsed) => parsed,
                Err(_) => return WispSettings::default(),
            };
            if settings.config_version < CURRENT_CONFIG_VERSION {
                if settings.tun_stack == "mixed" {
                    settings.tun_stack = "gvisor".to_string();
                }
                settings.tun_strict_route = false;
                settings.config_version = CURRENT_CONFIG_VERSION;
                let _ = save_settings(app_data_dir, &settings);
            }
            settings
        }
        Err(_) => WispSettings::default(),
    }
}

pub fn save_settings(app_data_dir: &Path, settings: &WispSettings) -> Result<(), String> {
    fs::create_dir_all(app_data_dir).map_err(|e| format!("Failed to create app data dir: {e}"))?;
    let path = app_data_dir.join("settings.json");
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Failed to serialize settings: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Failed to write settings.json: {e}"))
}

pub fn load_profiles(app_data_dir: &Path) -> Vec<ProfileMeta> {
    let path = app_data_dir.join("profiles.json");
    match fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

pub fn save_profiles(app_data_dir: &Path, profiles: &[ProfileMeta]) -> Result<(), String> {
    fs::create_dir_all(app_data_dir).map_err(|e| format!("Failed to create app data dir: {e}"))?;
    let path = app_data_dir.join("profiles.json");
    let json = serde_json::to_string_pretty(profiles)
        .map_err(|e| format!("Failed to serialize profiles: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Failed to write profiles.json: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_legacy_settings_with_defaults_for_new_fields() {
        let tmp = std::env::temp_dir().join(format!("wisp-settings-legacy-{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        let legacy_json = r#"{
            "mixedPort": 7890,
            "allowLan": true,
            "mode": "global",
            "logLevel": "info",
            "systemProxy": true,
            "corePath": null,
            "activeProfileId": "abc123"
        }"#;
        fs::write(tmp.join("settings.json"), legacy_json).unwrap();

        let loaded = load_settings(&tmp);
        assert_eq!(loaded.mixed_port, 7890);
        assert!(loaded.allow_lan);
        assert_eq!(loaded.mode, "global");
        assert!(!loaded.tun_enabled);
        assert_eq!(loaded.tun_stack, "gvisor");
        assert!(loaded.tun_auto_route);
        assert!(loaded.tun_auto_detect_interface);
        assert!(!loaded.tun_strict_route);
        assert_eq!(loaded.tun_mtu, 1500);
        assert!(!loaded.auto_launch);
        assert!(!loaded.silent_start);
        assert!(!loaded.auto_lightweight_mode);
        assert_eq!(loaded.auto_lightweight_delay_mins, 10);
        assert_eq!(loaded.config_version, CURRENT_CONFIG_VERSION);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn migrates_legacy_mixed_stack_to_gvisor_once_and_respects_v2_choices() {
        let tmp = std::env::temp_dir().join(format!("wisp-settings-mig-{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();

        // Pre-v2 config with "mixed" and tunStrictRoute=true -> migrated once to v2 gvisor + false
        let v1_json = r#"{
            "mixedPort": 7897,
            "allowLan": false,
            "mode": "rule",
            "logLevel": "warning",
            "systemProxy": false,
            "corePath": null,
            "activeProfileId": "p1",
            "tunEnabled": true,
            "tunStack": "mixed",
            "tunStrictRoute": true
        }"#;
        fs::write(tmp.join("settings.json"), v1_json).unwrap();

        let migrated = load_settings(&tmp);
        assert_eq!(migrated.tun_stack, "gvisor");
        assert!(!migrated.tun_strict_route);
        assert_eq!(migrated.config_version, 2);

        // User explicitly switches back to "mixed" on config_version=2 -> must NOT be overwritten
        let mut manual = migrated;
        manual.tun_stack = "mixed".to_string();
        manual.tun_strict_route = true;
        save_settings(&tmp, &manual).unwrap();

        let reloaded = load_settings(&tmp);
        assert_eq!(reloaded.tun_stack, "mixed");
        assert!(reloaded.tun_strict_route);
        assert_eq!(reloaded.config_version, 2);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn falls_back_to_default_on_corrupted_settings_json() {
        let tmp =
            std::env::temp_dir().join(format!("wisp-settings-corrupt-{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        fs::write(tmp.join("settings.json"), "{broken json").unwrap();

        let loaded = load_settings(&tmp);
        assert_eq!(loaded.mixed_port, 17890);
        assert_eq!(loaded.mode, "rule");
        assert_eq!(loaded.tun_stack, "gvisor");
        assert!(!loaded.tun_strict_route);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn deserializes_legacy_profile_meta_without_home_url() {
        let legacy_json = r#"{
            "id": "p1",
            "name": "Example",
            "url": "https://sub.example.com/api/v1/client/token",
            "updatedAt": 1700000000000,
            "userinfo": null
        }"#;

        let parsed: ProfileMeta = serde_json::from_str(legacy_json).expect("should deserialize");
        assert_eq!(parsed.id, "p1");
        assert_eq!(parsed.home_url, None);
    }
}
