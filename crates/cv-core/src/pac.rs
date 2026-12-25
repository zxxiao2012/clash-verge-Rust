//! PAC 自动配置文件生成（对齐原版 pac 模板）
use crate::model::Verge;
use anyhow::Result;
use std::path::PathBuf;

pub fn pac_file_path() -> PathBuf {
    crate::dirs::app_dir().join("pac.js")
}

/// 生成 pac.js 内容
pub fn build_pac_script(verge: &Verge) -> String {
    let bypass = verge.effective_bypass();
    let items: Vec<String> = bypass
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "<local>")
        .map(|s| format!("shExpMatch(host, \"{s}\")"))
        .collect();
    let checks = if items.is_empty() {
        String::new()
    } else {
        format!(" ||\n    {}", items.join(" ||\n    "))
    };
    let mixed = verge.verge_mixed_port;
    let socks = verge.verge_socks_port;
    format!(
        r#"// Clash Verge Rust 生成的 PAC 文件
// 由系统代理 PAC 模式使用；手动修改会在下次切换时被覆盖

function FindProxyForURL(url, host) {{
  if (
    isPlainHostName(host) ||
    shExpMatch(host, "localhost"){checks}
  ) return "DIRECT";

  return "PROXY 127.0.0.1:{mixed}; SOCKS5 127.0.0.1:{socks}; DIRECT";
}}"#
    )
}

/// 写 pac.js 并返回可用的 file:// URL
pub fn write_pac_file(verge: &Verge) -> Result<String> {
    let path = pac_file_path();
    let script = build_pac_script(verge);
    std::fs::write(&path, script)?;
    #[cfg(target_os = "windows")]
    let url = format!("file:///{}", path.to_string_lossy().replace('\\', "/"));
    #[cfg(not(target_os = "windows"))]
    let url = format!("file://{}", path.to_string_lossy());
    Ok(url)
}
