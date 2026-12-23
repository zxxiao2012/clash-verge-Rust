use std::path::{Path, PathBuf};

/// 平台数据根目录（跨平台）
/// - Windows: %APPDATA%\clash-verge-cust
/// - macOS:   ~/Library/Application Support/clash-verge-cust
/// - Linux:   ~/.config/clash-verge-cust （$XDG_CONFIG_HOME 优先）
fn data_root() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| home_dir())
            .unwrap_or_else(|| PathBuf::from("."))
    }
    #[cfg(target_os = "macos")]
    {
        home_dir()
            .map(|h| h.join("Library").join("Application Support"))
            .unwrap_or_else(|| PathBuf::from("."))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| home_dir().map(|h| h.join(".config")))
            .unwrap_or_else(|| PathBuf::from("."))
    }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// 可执行文件所在目录（便携/捆绑布局优先）
pub fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))
}

/// 应用数据目录
pub fn app_dir() -> PathBuf {
    let base = data_root().join("clash-verge-cust");
    let _ = std::fs::create_dir_all(&base);
    base
}

pub fn profiles_dir() -> PathBuf {
    let p = app_dir().join("profiles");
    let _ = std::fs::create_dir_all(&p);
    p
}

pub fn logs_dir() -> PathBuf {
    let p = app_dir().join("logs");
    let _ = std::fs::create_dir_all(&p);
    p
}

pub fn verge_yaml() -> PathBuf {
    app_dir().join("verge.yaml")
}

pub fn profiles_yaml() -> PathBuf {
    app_dir().join("profiles.yaml")
}

pub fn runtime_yaml() -> PathBuf {
    app_dir().join("runtime.yaml")
}

/// DNS 覆盖配置（对应原版 dns_config.yaml）
pub fn dns_config_yaml() -> PathBuf {
    app_dir().join("dns_config.yaml")
}

#[cfg(target_os = "windows")]
const CORE_NAMES: [&str; 2] = ["verge-mihomo.exe", "mihomo.exe"];
#[cfg(not(target_os = "windows"))]
const CORE_NAMES: [&str; 2] = ["verge-mihomo", "mihomo"];

/// 搜索可用的 mihomo 内核路径
pub fn locate_core(explicit: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    // 1. 本应用数据目录
    for name in CORE_NAMES {
        let p = app_dir().join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    // 2. 可执行文件同目录（安装包捆绑布局）
    if let Some(dir) = exe_dir() {
        for name in CORE_NAMES {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
        #[cfg(target_os = "macos")]
        {
            // macOS .app 包内 Resources
            let res = dir.join("../Resources");
            for name in CORE_NAMES {
                let p = res.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    // 3. 已安装的 Clash Verge
    if let Some(p) = locate_installed_core() {
        return Some(p);
    }
    // 4. 当前目录 / PATH
    for name in CORE_NAMES {
        let p = PathBuf::from(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

#[cfg(target_os = "windows")]
pub fn installed_verge_dir() -> Option<PathBuf> {
    for base in ["C:\\Program Files", "C:\\Program Files (x86)"] {
        let d = PathBuf::from(base).join("Clash Verge");
        if d.join("clash-verge.exe").is_file() {
            return Some(d);
        }
    }
    None
}

#[cfg(target_os = "macos")]
pub fn installed_verge_dir() -> Option<PathBuf> {
    let d = PathBuf::from("/Applications/Clash Verge.app/Contents");
    if d.join("MacOS/clash-verge").is_file() {
        return Some(d);
    }
    None
}

#[cfg(target_os = "linux")]
pub fn installed_verge_dir() -> Option<PathBuf> {
    for d in ["/usr/lib/clash-verge", "/opt/Clash Verge", "/opt/clash-verge"] {
        let p = PathBuf::from(d);
        if p.join("clash-verge").is_file() {
            return Some(p);
        }
    }
    None
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub fn installed_verge_dir() -> Option<PathBuf> {
    None
}

pub fn locate_installed_core() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let name = "verge-mihomo.exe";
    #[cfg(not(target_os = "windows"))]
    let name = "verge-mihomo";
    installed_verge_dir()
        .map(|d| if cfg!(target_os = "macos") { d.join("MacOS") } else { d })
        .map(|d| d.join(name))
        .filter(|p| p.is_file())
}

/// 已安装 Clash Verge 的用户数据目录
pub fn installed_verge_appdata() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let bases: Vec<PathBuf> = {
        let mut v = vec![];
        if let Some(b) = std::env::var_os("APPDATA").map(PathBuf::from) {
            v.push(b);
        }
        if let Some(h) = home_dir() {
            v.push(h.join("AppData").join("Roaming"));
        }
        v
    };
    #[cfg(target_os = "macos")]
    let bases: Vec<PathBuf> = home_dir()
        .map(|h| vec![h.join("Library/Application Support")])
        .unwrap_or_default();
    #[cfg(all(unix, not(target_os = "macos")))]
    let bases: Vec<PathBuf> = {
        let mut v: Vec<PathBuf> = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|x| !x.is_empty())
            .map(PathBuf::from)
            .into_iter()
            .collect();
        if let Some(h) = home_dir() {
            v.push(h.join(".config"));
        }
        v
    };
    for base in bases {
        for name in [
            "io.github.clash-verge-rev.clash-verge-rev",
            "clash-verge",
            "clash-verge-rev",
        ] {
            let d = base.join(name);
            if d.join("verge.yaml").is_file() {
                return Some(d);
            }
        }
    }
    None
}

/// 把已安装 Clash Verge 的内核与 geo 资源复制到本应用数据目录
pub fn copy_installed_core() -> anyhow::Result<PathBuf> {
    let src = locate_installed_core()
        .ok_or_else(|| anyhow::anyhow!("未找到已安装的 Clash Verge 内核"))?;
    let dst_dir = app_dir();
    #[cfg(target_os = "windows")]
    let dst_name = "verge-mihomo.exe";
    #[cfg(not(target_os = "windows"))]
    let dst_name = "verge-mihomo";
    std::fs::copy(&src, dst_dir.join(dst_name))?;
    if let Some(inst) = installed_verge_dir() {
        let res = inst.join(if cfg!(target_os = "macos") { "Resources" } else { "resources" });
        for name in ["Country.mmdb", "ASN.mmdb", "geoip.dat", "geosite.dat"] {
            let f = res.join(name);
            if f.is_file() && !dst_dir.join(name).is_file() {
                std::fs::copy(&f, dst_dir.join(name))?;
            }
        }
    }
    Ok(dst_dir.join(dst_name))
}

pub fn exists(p: &Path) -> bool {
    p.exists()
}
