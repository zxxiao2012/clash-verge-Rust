//! Windows UWP 回环解除（对齐原版 UWP Tool）
//! UWP 应用默认禁止访问本机回环地址，需要 CheckNetIsolation 逐包豁免。
#![cfg(target_os = "windows")]

use anyhow::{Context, Result};

/// 为所有 UWP/AppX 包添加回环豁免，返回 (成功数, 总数)
pub fn exempt_all_uwp() -> Result<(u32, u32)> {
    let ps = r#"
$ErrorActionPreference = 'SilentlyContinue'
$pkgs = Get-AppxPackage | Where-Object { $_.PackageFamilyName }
$total = $pkgs.Count
$ok = 0
foreach ($p in $pkgs) {
  CheckNetIsolation LoopbackExempt -a -n="$($p.PackageFamilyName)" | Out-Null
  if ($LASTEXITCODE -eq 0) { $ok++ }
}
"$ok`n$total"
"#;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .output()
        .context("启动 powershell 失败")?;
    if !out.status.success() {
        anyhow::bail!(
            "UWP 回环解除失败（通常需要管理员权限）: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let ok: u32 = lines.next().and_then(|l| l.trim().parse().ok()).unwrap_or(0);
    let total: u32 = lines.next().and_then(|l| l.trim().parse().ok()).unwrap_or(0);
    Ok((ok, total))
}
