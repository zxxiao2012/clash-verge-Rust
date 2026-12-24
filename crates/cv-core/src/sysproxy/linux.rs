//! Linux 系统代理（GNOME gsettings；其他桌面环境返回未受支持）
use anyhow::{Context, Result};
use std::process::Command;

fn gsettings(args: &[&str]) -> Result<String> {
    let out = Command::new("gsettings")
        .args(args)
        .output()
        .with_context(|| format!("gsettings {:?}", args))?;
    if !out.status.success() {
        anyhow::bail!("gsettings 失败: {}", String::from_utf8_lossy(&out.stderr));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn get_sysproxy() -> Option<(String, String)> {
    let mode = gsettings(&["get", "org.gnome.system.proxy", "mode"]).ok()?;
    if !mode.contains("manual") {
        return None;
    }
    let host = gsettings(&["get", "org.gnome.system.proxy.http", "host"]).ok()?;
    let port = gsettings(&["get", "org.gnome.system.proxy.http", "port"]).ok()?;
    let ignore = gsettings(&["get", "org.gnome.system.proxy", "ignore-hosts"]).unwrap_or_default();
    let bypass = ignore
        .trim_matches(|c| c == '[' || c == ']')
        .split(',')
        .map(|s| s.trim().trim_matches('\''))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    Some((format!("{}:{}", host.trim_matches('\''), port), bypass))
}

pub fn set_sysproxy(port: u16, bypass: &str) -> Result<()> {
    gsettings(&["set", "org.gnome.system.proxy.http", "host", "127.0.0.1"])?;
    gsettings(&["set", "org.gnome.system.proxy.http", "port", &port.to_string()])?;
    gsettings(&["set", "org.gnome.system.proxy.https", "host", "127.0.0.1"])?;
    gsettings(&["set", "org.gnome.system.proxy.https", "port", &port.to_string()])?;
    let mut items: Vec<String> = bypass
        .split(';')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| format!("'{s}'"))
        .collect();
    items.push("'localhost'".into());
    items.push("'127.0.0.0/8'".into());
    items.push("'::1'".into());
    let arr = format!("[{}]", items.join(", "));
    gsettings(&["set", "org.gnome.system.proxy", "ignore-hosts", &arr])?;
    gsettings(&["set", "org.gnome.system.proxy", "mode", "'manual'"])?;
    Ok(())
}

pub fn clear_sysproxy() -> Result<()> {
    gsettings(&["set", "org.gnome.system.proxy", "mode", "'none'"])?;
    Ok(())
}

/// PAC 模式：GNOME 自动代理
pub fn set_pac(url: &str) -> Result<()> {
    gsettings(&["set", "org.gnome.system.proxy", "autoconfig-url", &format!("'{url}'")])?;
    gsettings(&["set", "org.gnome.system.proxy", "mode", "'auto'"])?;
    Ok(())
}

pub fn clear_pac() -> Result<()> {
    gsettings(&["set", "org.gnome.system.proxy", "mode", "'none'"])?;
    Ok(())
}

pub fn is_elevated() -> bool {
    unsafe { libc::geteuid() == 0 }
}
