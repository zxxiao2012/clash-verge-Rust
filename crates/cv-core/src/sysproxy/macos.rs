//! macOS 系统代理（networksetup，逐网络服务）
use anyhow::{Context, Result};
use std::process::Command;

fn run(args: &[&str]) -> Result<String> {
    let out = Command::new("networksetup")
        .args(args)
        .output()
        .with_context(|| format!("networksetup {:?}", args))?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// 列出所有网络服务（跳过首行说明；带 * 前缀的为禁用服务，仍可设置）
fn services() -> Vec<String> {
    match run(&["-listallnetworkservices"]) {
        Ok(text) => text
            .lines()
            .skip(1)
            .map(|l| l.trim().trim_start_matches('*').trim().to_string())
            .filter(|l| !l.is_empty())
            .collect(),
        Err(_) => vec![],
    }
}

pub fn get_sysproxy() -> Option<(String, String)> {
    let svc = services().first()?.clone();
    let out = run(&["-getwebproxy", &svc]).ok()?;
    let enabled = out.lines().any(|l| l.trim().starts_with("Enabled") && l.contains("Yes"));
    if !enabled {
        return None;
    }
    let server = out
        .lines()
        .find(|l| l.trim().starts_with("Server"))
        .and_then(|l| l.split(':').nth(1).map(|s| s.trim().to_string()))
        .unwrap_or_default();
    let port = out
        .lines()
        .find(|l| l.trim().starts_with("Port"))
        .and_then(|l| l.split(':').nth(1).map(|s| s.trim().to_string()))
        .unwrap_or_default();
    let bypass = run(&["-getproxybypassdomains", &svc])
        .map(|t| t.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && l != "There aren't any bypass domains set").collect::<Vec<_>>().join(", "))
        .unwrap_or_default();
    Some((format!("{server}:{port}"), bypass))
}

pub fn set_sysproxy(port: u16, bypass: &str) -> Result<()> {
    let host = "127.0.0.1";
    let bypass_list: Vec<&str> = bypass.split(';').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    for svc in services() {
        for proto in ["webproxy", "securewebproxy"] {
            let set = format!("-set{proto}");
            let _ = run(&[&set, &svc, host, &port.to_string()]);
        }
        let bypass_arg = if bypass_list.is_empty() { "EMPTY".to_string() } else { bypass_list.join(" ") };
        let _ = run(&["-setproxybypassdomains", &svc, &bypass_arg]);
    }
    Ok(())
}

pub fn clear_sysproxy() -> Result<()> {
    for svc in services() {
        let _ = run(&["-setwebproxystate", &svc, "off"]);
        let _ = run(&["-setsecurewebproxystate", &svc, "off"]);
        let _ = run(&["-setautoproxystate", &svc, "off"]);
    }
    Ok(())
}

/// PAC 模式：每个网络服务设置自动代理 URL
pub fn set_pac(url: &str) -> Result<()> {
    for svc in services() {
        let _ = run(&["-setautoproxyurl", &svc, url]);
        let _ = run(&["-setautoproxystate", &svc, "on"]);
        let _ = run(&["-setwebproxystate", &svc, "off"]);
        let _ = run(&["-setsecurewebproxystate", &svc, "off"]);
    }
    Ok(())
}

pub fn clear_pac() -> Result<()> {
    for svc in services() {
        let _ = run(&["-setautoproxystate", &svc, "off"]);
    }
    Ok(())
}

pub fn is_elevated() -> bool {
    unsafe { libc::geteuid() == 0 }
}
