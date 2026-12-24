//! 系统代理（跨平台）
//! - Windows: 注册表 Internet Settings + WinINet 刷新
//! - macOS:   networksetup 逐网络服务设置 HTTP/HTTPS 代理
//! - Linux:   GNOME gsettings（其他桌面环境仅提示）

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod imp;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod imp;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod imp;
#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
#[path = "other.rs"]
mod imp;

pub use imp::{clear_pac, clear_sysproxy, get_sysproxy, set_pac, set_sysproxy};

/// 当前进程是否有管理员/root 权限
pub fn is_elevated() -> bool {
    imp::is_elevated()
}

/// Windows 兼容别名
pub fn is_admin() -> bool {
    is_elevated()
}
