//! 以管理员/root 权限重启本程序
/// 以管理员身份运行任意可执行文件（Windows：runas 触发 UAC；Unix：sudo/pkexec）
#[cfg(target_os = "windows")]
pub fn run_elevated(exe: &str, args: &[&str]) -> bool {
    let mut cmd = runas::Command::new(exe);
    for a in args {
        cmd.arg(a);
    }
    cmd.status().is_ok()
}

#[cfg(target_os = "windows")]
pub fn restart_elevated(extra_args: &[&str]) -> bool {
    let exe = std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned());
    let Some(exe) = exe else { return false };
    let mut cmd = runas::Command::new(&exe);
    cmd.arg("--elevated");
    for a in extra_args {
        cmd.arg(a);
    }
    cmd.status().is_ok()
}

/// macOS：osascript 管理员授权；Linux：pkexec
#[cfg(target_os = "macos")]
pub fn restart_elevated(extra_args: &[&str]) -> bool {
    let exe = std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned());
    let Some(exe) = exe else { return false };
    let mut inner = format!("\"{}\" --elevated", exe.replace('\\', "\\\\").replace('"', "\\\""));
    for a in extra_args {
        inner.push(' ');
        inner.push_str(a);
    }
    let script = format!("do shell script \"{inner}\" with administrator privileges");
    std::process::Command::new("osascript")
        .arg("-e")
        .arg(&script)
        .spawn()
        .is_ok()
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn restart_elevated(extra_args: &[&str]) -> bool {
    let exe = std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned());
    let Some(exe) = exe else { return false };
    let mut cmd = std::process::Command::new("pkexec");
    cmd.arg("env");
    for k in ["DISPLAY", "XAUTHORITY", "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS"] {
        if let Some(v) = std::env::var_os(k) {
            cmd.arg(format!("{k}={}", v.to_string_lossy()));
        }
    }
    cmd.arg(&exe).arg("--elevated");
    for a in extra_args {
        cmd.arg(a);
    }
    cmd.spawn().is_ok()
}

#[cfg(not(any(target_os = "windows", unix)))]
pub fn restart_elevated(_extra_args: &[&str]) -> bool {
    false
}
