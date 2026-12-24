//! Windows 系统代理（注册表 Internet Settings + WinINet 刷新）
use anyhow::Result;
use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE};
use winreg::RegKey;

const INET_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

fn refresh() {
    unsafe {
        // INTERNET_OPTION_SETTINGS_CHANGED = 39, INTERNET_OPTION_REFRESH = 37
        windows_sys::Win32::Networking::WinInet::InternetSetOptionW(
            std::ptr::null_mut(),
            39,
            std::ptr::null(),
            0,
        );
        windows_sys::Win32::Networking::WinInet::InternetSetOptionW(
            std::ptr::null_mut(),
            37,
            std::ptr::null(),
            0,
        );
    }
}

pub fn get_sysproxy() -> Option<(String, String)> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu.open_subkey_with_flags(INET_KEY, KEY_QUERY_VALUE).ok()?;
    let enabled: u32 = key.get_value("ProxyEnable").ok()?;
    if enabled != 1 {
        return None;
    }
    let server: String = key.get_value("ProxyServer").unwrap_or_default();
    let bypass: String = key.get_value("ProxyOverride").unwrap_or_default();
    Some((server, bypass))
}

pub fn set_sysproxy(port: u16, bypass: &str) -> Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(INET_KEY)?;
    key.set_value("ProxyEnable", &1u32)?;
    key.set_value("ProxyServer", &format!("127.0.0.1:{port}"))?;
    key.set_value("ProxyOverride", &bypass)?;
    refresh();
    Ok(())
}

pub fn clear_sysproxy() -> Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(INET_KEY)?;
    key.set_value("ProxyEnable", &0u32)?;
    let _ = key.delete_value("ProxyServer");
    let _ = key.delete_value("ProxyOverride");
    let _ = key.delete_value("AutoConfigURL");
    refresh();
    Ok(())
}

/// PAC 模式：AutoConfigURL 指向本地 pac.js（file:// URL），关闭手动代理
pub fn set_pac(url: &str) -> Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(INET_KEY)?;
    key.set_value("ProxyEnable", &0u32)?;
    key.set_value("AutoConfigURL", &url)?;
    refresh();
    Ok(())
}

pub fn clear_pac() -> Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(INET_KEY)?;
    let _ = key.delete_value("AutoConfigURL");
    refresh();
    Ok(())
}

pub fn is_elevated() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevated = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevated as *mut _ as *mut core::ffi::c_void,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elevated.TokenIsElevated != 0
    }
}
