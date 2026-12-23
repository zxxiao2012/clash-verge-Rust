//! 其他平台占位实现
use anyhow::Result;

pub fn get_sysproxy() -> Option<(String, String)> {
    None
}

pub fn set_sysproxy(_port: u16, _bypass: &str) -> Result<()> {
    anyhow::bail!("当前平台不支持设置系统代理")
}

pub fn clear_sysproxy() -> Result<()> {
    anyhow::bail!("当前平台不支持设置系统代理")
}

pub fn is_elevated() -> bool {
    cfg!(unix) && unsafe { libc::geteuid() == 0 }
}
