#[cfg(target_os = "macos")]
use std::fs;
#[cfg(target_os = "macos")]
use std::path::PathBuf;

#[cfg(all(unix, not(target_os = "macos")))]
use std::fs;
#[cfg(all(unix, not(target_os = "macos")))]
use std::path::PathBuf;

pub fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub fn build_macos_launch_agent_plist(exe_path: &str, silent: bool) -> String {
    let escaped_exe = escape_xml(exe_path);
    let args = if silent {
        format!(
            "    <array>\n      <string>{escaped_exe}</string>\n      <string>--silent</string>\n    </array>"
        )
    } else {
        format!("    <array>\n      <string>{escaped_exe}</string>\n    </array>")
    };

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
  <dict>\n\
    <key>Label</key>\n\
    <string>io.github.skyiimaple.wisp</string>\n\
    <key>ProgramArguments</key>\n\
{args}\n\
    <key>RunAtLoad</key>\n\
    <true/>\n\
    <key>KeepAlive</key>\n\
    <false/>\n\
  </dict>\n\
</plist>\n"
    )
}

#[cfg(target_os = "macos")]
fn plist_path() -> Result<PathBuf, String> {
    let home = std::env::var("HOME").map_err(|_| "无法获取 HOME 环境变量".to_string())?;
    Ok(PathBuf::from(home)
        .join("Library")
        .join("LaunchAgents")
        .join("io.github.skyiimaple.wisp.plist"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn desktop_entry_path() -> Result<PathBuf, String> {
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map_err(|_| "无法获取用户配置目录".to_string())?;
    Ok(base.join("autostart").join("wisp.desktop"))
}

#[cfg(target_os = "macos")]
pub fn set_auto_launch(enable: bool, silent: bool) -> Result<(), String> {
    let path = plist_path()?;
    if enable {
        let exe = std::env::current_exe()
            .map_err(|e| format!("无法获取当前可执行文件路径: {e}"))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("创建 LaunchAgents 目录失败: {e}"))?;
        }
        let plist = build_macos_launch_agent_plist(&exe.to_string_lossy(), silent);
        fs::write(&path, plist).map_err(|e| format!("写入开机自启配置失败: {e}"))?;
    } else if path.exists() {
        fs::remove_file(&path).map_err(|e| format!("移除开机自启配置失败: {e}"))?;
    }
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn set_auto_launch(enable: bool, silent: bool) -> Result<(), String> {
    let path = desktop_entry_path()?;
    if enable {
        let exe = std::env::current_exe()
            .map_err(|e| format!("无法获取当前可执行文件路径: {e}"))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("创建 autostart 目录失败: {e}"))?;
        }
        let exec_line = if silent {
            format!("\"{}\" --silent", exe.to_string_lossy())
        } else {
            format!("\"{}\"", exe.to_string_lossy())
        };
        let desktop = format!(
            "[Desktop Entry]\nType=Application\nName=Wisp\nExec={exec_line}\nX-GNOME-Autostart-enabled=true\n"
        );
        fs::write(&path, desktop).map_err(|e| format!("写入开机自启配置失败: {e}"))?;
    } else if path.exists() {
        fs::remove_file(&path).map_err(|e| format!("移除开机自启配置失败: {e}"))?;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn set_auto_launch(enable: bool, silent: bool) -> Result<(), String> {
    use std::process::Command;
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    if enable {
        let exe = std::env::current_exe()
            .map_err(|e| format!("无法获取当前可执行文件路径: {e}"))?;
        let val = if silent {
            format!("\"{}\" --silent", exe.to_string_lossy())
        } else {
            format!("\"{}\"", exe.to_string_lossy())
        };
        let status = Command::new("reg")
            .args(["add", key, "/v", "Wisp", "/t", "REG_SZ", "/d", &val, "/f"])
            .status()
            .map_err(|e| format!("调用 reg.exe 失败: {e}"))?;
        if !status.success() {
            return Err("写入 Windows 开机自启注册表失败".to_string());
        }
    } else {
        let _ = Command::new("reg")
            .args(["delete", key, "/v", "Wisp", "/f"])
            .status();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_macos_launch_agent_plist() {
        let xml = build_macos_launch_agent_plist("/Applications/Wisp.app/Contents/MacOS/Wisp", true);
        assert!(xml.contains("<string>io.github.skyiimaple.wisp</string>"));
        assert!(xml.contains("<string>/Applications/Wisp.app/Contents/MacOS/Wisp</string>"));
        assert!(xml.contains("<string>--silent</string>"));
        assert!(xml.contains("<key>RunAtLoad</key>"));
    }

    #[test]
    fn escapes_xml_special_characters() {
        assert_eq!(escape_xml("a&b<c>\"'"), "a&amp;b&lt;c&gt;&quot;&apos;");
    }
}
