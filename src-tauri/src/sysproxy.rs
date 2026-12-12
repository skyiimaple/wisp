use std::path::Path;

pub const TUN_DNS_PLACEHOLDER: &str = "223.6.6.6";

#[cfg(target_os = "macos")]
fn parse_network_services(raw: &str) -> Vec<String> {
    raw.lines()
        .map(str::trim)
        .filter(|line| {
            !line.is_empty() && !line.starts_with('*') && !line.starts_with("An asterisk")
        })
        .map(ToString::to_string)
        .collect()
}

#[cfg(target_os = "macos")]
fn parse_scutil_value(raw: &str, key: &str) -> Option<String> {
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.trim() == key {
                let val = v.trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn is_valid_dns_ip_line(line: &str) -> bool {
    let candidate = line.split('%').next().unwrap_or("").trim();
    !candidate.is_empty() && candidate.parse::<std::net::IpAddr>().is_ok()
}

#[cfg(target_os = "macos")]
fn parse_dns_servers_output(raw: &str, service_name: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let none_msg = format!("There aren't any DNS Servers set on {service_name}.");
    if trimmed == none_msg {
        return Some("empty".to_string());
    }

    let mut addrs = Vec::new();
    for line in trimmed.lines() {
        let item = line.trim();
        if item.is_empty() {
            continue;
        }
        if !is_valid_dns_ip_line(item) {
            return None;
        }
        addrs.push(item.to_string());
    }
    if addrs.is_empty() {
        None
    } else {
        Some(addrs.join("\n"))
    }
}

#[cfg(target_os = "macos")]
fn scutil_value(dict_path: &str, key: &str) -> Option<String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut child = Command::new("scutil")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "show {dict_path}");
        let _ = writeln!(stdin, "quit");
    }

    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    parse_scutil_value(&String::from_utf8_lossy(&out.stdout), key)
}

#[cfg(target_os = "macos")]
fn get_service_dns(service_name: &str) -> Result<String, String> {
    let out = std::process::Command::new("networksetup")
        .args(["-getdnsservers", service_name])
        .output()
        .map_err(|e| format!("Failed to query DNS for {service_name}: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("networksetup -getdnsservers failed for {service_name}")
        } else {
            stderr
        });
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    parse_dns_servers_output(&stdout, service_name).ok_or_else(|| {
        format!(
            "Unexpected DNS server output for {service_name}: {}",
            stdout.trim()
        )
    })
}

#[cfg(target_os = "macos")]
fn flush_macos_dns_cache() {
    let _ = std::process::Command::new("dscacheutil")
        .arg("-flushcache")
        .output();
}

#[cfg(target_os = "macos")]
fn resolve_primary_dns_service() -> Option<(String, String)> {
    if let Some(service_id) = scutil_value("State:/Network/Global/IPv4", "PrimaryService") {
        let setup_path = format!("Setup:/Network/Service/{service_id}");
        if let Some(service_name) = scutil_value(&setup_path, "UserDefinedName") {
            return Some((service_id, service_name));
        }
    }

    if let Ok(out) = std::process::Command::new("networksetup")
        .arg("-listallnetworkservices")
        .output()
    {
        if out.status.success() {
            let services = parse_network_services(&String::from_utf8_lossy(&out.stdout));
            if services.iter().any(|s| s == "Wi-Fi") {
                return Some(("fallback-wifi".to_string(), "Wi-Fi".to_string()));
            }
        }
    }

    None
}

#[cfg(target_os = "macos")]
pub fn apply_tun_dns(app_data_dir: &Path, enable: bool) -> Result<(), String> {
    let backup_dir = app_data_dir.join(".original_dns");

    if enable {
        let Some((service_id, service_name)) = resolve_primary_dns_service() else {
            return Err("No active primary macOS network service found for TUN DNS".to_string());
        };
        let current_dns = get_service_dns(&service_name)?;
        let backup_path = backup_dir.join(&service_id);

        if current_dns != TUN_DNS_PLACEHOLDER {
            run_networksetup(&["-setdnsservers", &service_name, TUN_DNS_PLACEHOLDER])?;
            std::fs::create_dir_all(&backup_dir)
                .map_err(|e| format!("Failed to create .original_dns dir: {e}"))?;
            std::fs::write(&backup_path, format!("{current_dns}\n"))
                .map_err(|e| format!("Failed to write DNS backup: {e}"))?;
            flush_macos_dns_cache();
        } else if !backup_path.exists() {
            std::fs::create_dir_all(&backup_dir)
                .map_err(|e| format!("Failed to create .original_dns dir: {e}"))?;
            std::fs::write(&backup_path, "empty\n")
                .map_err(|e| format!("Failed to write fallback DNS backup: {e}"))?;
        }
        return Ok(());
    }

    if !backup_dir.is_dir() {
        return Ok(());
    }

    let entries = std::fs::read_dir(&backup_dir)
        .map_err(|e| format!("Failed to read .original_dns dir: {e}"))?;
    let mut last_err: Option<String> = None;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(key) = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(ToString::to_string)
        else {
            continue;
        };
        let service_name = if key == "fallback-wifi" {
            Some("Wi-Fi".to_string())
        } else {
            scutil_value(&format!("Setup:/Network/Service/{key}"), "UserDefinedName")
        };

        let Some(service_name) = service_name else {
            let _ = std::fs::remove_file(&path);
            continue;
        };

        match get_service_dns(&service_name) {
            Ok(current_dns) => {
                if current_dns == TUN_DNS_PLACEHOLDER {
                    let raw_backup = std::fs::read_to_string(&path).unwrap_or_default();
                    let restore_tokens: Vec<&str> = raw_backup.split_whitespace().collect();
                    let args: Vec<&str> = if restore_tokens.is_empty()
                        || (restore_tokens.len() == 1 && restore_tokens[0] == TUN_DNS_PLACEHOLDER)
                    {
                        vec!["-setdnsservers", &service_name, "empty"]
                    } else {
                        let mut v = vec!["-setdnsservers", &service_name];
                        v.extend(restore_tokens);
                        v
                    };
                    if let Err(err) = run_networksetup(&args) {
                        last_err = Some(err);
                        continue;
                    }
                }
                let _ = std::fs::remove_file(&path);
            }
            Err(err) => {
                last_err = Some(err);
            }
        }
    }

    if let Ok(mut remaining) = std::fs::read_dir(&backup_dir) {
        if remaining.next().is_none() {
            let _ = std::fs::remove_dir(&backup_dir);
        }
    }
    flush_macos_dns_cache();

    if let Some(err) = last_err {
        Err(err)
    } else {
        Ok(())
    }
}

#[cfg(not(target_os = "macos"))]
pub fn apply_tun_dns(_app_data_dir: &Path, _enable: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "macos")]
fn run_networksetup(args: &[&str]) -> Result<(), String> {
    let out = std::process::Command::new("networksetup")
        .args(args)
        .output()
        .map_err(|e| format!("Failed to invoke networksetup: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("networksetup failed for {:?}", args)
        } else {
            stderr
        });
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn apply_system_proxy(enable: bool, port: u16) -> Result<(), String> {
    let out = std::process::Command::new("networksetup")
        .arg("-listallnetworkservices")
        .output()
        .map_err(|e| format!("Failed to list macOS network services: {e}"))?;

    if !out.status.success() {
        return Err("networksetup -listallnetworkservices failed".to_string());
    }

    let services = parse_network_services(&String::from_utf8_lossy(&out.stdout));
    if services.is_empty() {
        return Err("No active macOS network services found".to_string());
    }

    let port_str = port.to_string();
    let mut succeeded = 0usize;
    let mut last_err = String::new();

    for svc in &services {
        let res = if enable {
            run_networksetup(&["-setwebproxy", svc, "127.0.0.1", &port_str])
                .and_then(|_| {
                    run_networksetup(&["-setsecurewebproxy", svc, "127.0.0.1", &port_str])
                })
                .and_then(|_| {
                    run_networksetup(&["-setsocksfirewallproxy", svc, "127.0.0.1", &port_str])
                })
                .and_then(|_| {
                    run_networksetup(&[
                        "-setproxybypassdomains",
                        svc,
                        "127.0.0.1",
                        "localhost",
                        "*.local",
                        "10.0.0.0/8",
                        "172.16.0.0/12",
                        "192.168.0.0/16",
                    ])
                })
        } else {
            run_networksetup(&["-setwebproxystate", svc, "off"])
                .and_then(|_| run_networksetup(&["-setsecurewebproxystate", svc, "off"]))
                .and_then(|_| run_networksetup(&["-setsocksfirewallproxystate", svc, "off"]))
        };

        match res {
            Ok(()) => succeeded += 1,
            Err(err) => last_err = err,
        }
    }

    if succeeded == 0 {
        return Err(if last_err.is_empty() {
            "Failed to update macOS system proxy".to_string()
        } else {
            last_err
        });
    }

    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn default_bypass() -> String {
    #[cfg(target_os = "windows")]
    {
        "localhost;127.*;10.*;172.16.*;192.168.*;<local>".to_string()
    }
    #[cfg(not(target_os = "windows"))]
    {
        "localhost,127.0.0.1,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,*.local".to_string()
    }
}

#[cfg(not(target_os = "macos"))]
pub fn apply_system_proxy(enable: bool, port: u16) -> Result<(), String> {
    use sysproxy::Sysproxy;
    let proxy = Sysproxy {
        enable,
        host: if enable {
            "127.0.0.1".to_string()
        } else {
            String::new()
        },
        port: if enable { port } else { 0 },
        bypass: if enable {
            default_bypass()
        } else {
            String::new()
        },
    };
    proxy
        .set_system_proxy()
        .map_err(|e| format!("Failed to update system proxy: {e}"))
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::{parse_dns_servers_output, parse_network_services, parse_scutil_value};

    #[test]
    fn parses_enabled_network_services_only() {
        let sample = "\
An asterisk (*) denotes that a network service is disabled.
*Bluetooth PAN
USB 10/100/1000 LAN
Thunderbolt Bridge
Wi-Fi
";
        assert_eq!(
            parse_network_services(sample),
            vec![
                "USB 10/100/1000 LAN".to_string(),
                "Thunderbolt Bridge".to_string(),
                "Wi-Fi".to_string(),
            ]
        );
    }

    #[test]
    fn parses_scutil_values_cleanly() {
        let sample = "\
<dictionary> {
  PrimaryInterface : en0
  PrimaryService : F4D27978-BD05-4AD2-9157-27C6052C1A85
  UserDefinedName : Wi-Fi
}
";
        assert_eq!(
            parse_scutil_value(sample, "PrimaryService").as_deref(),
            Some("F4D27978-BD05-4AD2-9157-27C6052C1A85")
        );
        assert_eq!(
            parse_scutil_value(sample, "UserDefinedName").as_deref(),
            Some("Wi-Fi")
        );
        assert_eq!(parse_scutil_value(sample, "Missing"), None);
    }

    #[test]
    fn parses_dns_servers_output_across_formats() {
        assert_eq!(
            parse_dns_servers_output("There aren't any DNS Servers set on Wi-Fi.\n", "Wi-Fi")
                .as_deref(),
            Some("empty")
        );
        assert_eq!(
            parse_dns_servers_output("223.6.6.6\n", "Wi-Fi").as_deref(),
            Some("223.6.6.6")
        );
        assert_eq!(
            parse_dns_servers_output("211.136.192.6\n2409:8057:2000:2::8\n", "Wi-Fi").as_deref(),
            Some("211.136.192.6\n2409:8057:2000:2::8")
        );
        assert_eq!(
            parse_dns_servers_output("not-an-ip-address\n", "Wi-Fi"),
            None
        );
        assert_eq!(parse_dns_servers_output("   \n", "Wi-Fi"), None);
    }
}
