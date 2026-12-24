use crate::{dirs, util};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const DEFAULT_BYPASS: &str = "localhost;127.*;192.168.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;<local>";
pub const DEFAULT_LATENCY_URL: &str = "https://www.gstatic.com/generate_204";

/// 应用设置（字段名兼容原版 verge.yaml）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "snake_case")]
pub struct Verge {
    pub language: String,
    pub theme_mode: String, // light | dark
    pub clash_core: String,
    pub core_path: Option<String>, // 本复刻版扩展: 显式内核路径
    pub enable_tun_mode: bool,
    pub enable_auto_launch: bool,
    pub enable_silent_start: bool,
    pub enable_system_proxy: bool,
    pub enable_proxy_guard: bool,
    pub proxy_guard_duration: u64, // 秒
    pub use_default_bypass: bool,
    pub system_proxy_bypass: String,
    pub enable_dns_settings: bool,
    pub ipv6: bool,
    pub allow_lan: bool,
    pub log_level: String, // debug|info|warning|error
    pub clash_mode: String, // rule|global|direct (本复刻版扩展)
    pub tun_stack: String, // mixed|system|gvisor
    pub verge_mixed_port: u16,
    pub verge_socks_enabled: bool,
    pub verge_socks_port: u16,
    pub verge_http_enabled: bool,
    pub verge_port: u16,
    pub enable_external_controller: bool, // 外部控制器监听 0.0.0.0
    pub external_controller_secret: String,
    pub auto_close_connection: bool,
    pub default_latency_test: String,
    pub default_latency_timeout: u32, // ms
    pub close_to_tray: bool, // 本复刻版扩展: 关闭窗口时最小化到托盘
    pub unified_delay: bool,
    pub enable_builtin_enhanced: bool,
    /// 首页卡片开关（空 = 全部显示）
    pub home_cards: Vec<String>,
    /// 代理页组网格列数
    pub proxy_layout_column: u8,
    /// PAC 模式（系统代理走 pac.js 自动配置）
    pub enable_pac: bool,
    /// 服务模式：内核经 cv-service（SYSTEM）运行，TUN 免应用提权（仅 Windows）
    #[serde(default)]
    pub enable_service_mode: bool,
    /// 轻量模式：隐藏启动并暂停流量/连接轮询
    pub enable_lite_mode: bool,
    /// WebDAV 备份
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub webdav_url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub webdav_username: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub webdav_password: String,
    /// 全局热键（"Ctrl+Shift+X" 形式，空 = 未启用）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkey_sysproxy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkey_tun: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkey_window: Option<String>,
}

impl Default for Verge {
    fn default() -> Self {
        Self {
            language: "zh-CN".into(),
            theme_mode: "dark".into(),
            clash_core: "verge-mihomo".into(),
            core_path: None,
            enable_tun_mode: false,
            enable_auto_launch: false,
            enable_silent_start: false,
            enable_system_proxy: false,
            enable_proxy_guard: false,
            proxy_guard_duration: 30,
            use_default_bypass: true,
            system_proxy_bypass: String::new(),
            enable_dns_settings: false,
            ipv6: true,
            allow_lan: false,
            log_level: "info".into(),
            clash_mode: "rule".into(),
            tun_stack: "mixed".into(),
            verge_mixed_port: 7897,
            verge_socks_enabled: false,
            verge_socks_port: 7898,
            verge_http_enabled: false,
            verge_port: 7899,
            enable_external_controller: false,
            external_controller_secret: util::gen_secret(),
            auto_close_connection: false,
            default_latency_test: DEFAULT_LATENCY_URL.into(),
            default_latency_timeout: 5000,
            close_to_tray: true,
            unified_delay: true,
            enable_builtin_enhanced: true,
            home_cards: Vec::new(),
            proxy_layout_column: 2,
            enable_pac: false,
            enable_service_mode: false,
            enable_lite_mode: false,
            webdav_url: String::new(),
            webdav_username: String::new(),
            webdav_password: String::new(),
            hotkey_sysproxy: None,
            hotkey_tun: None,
            hotkey_window: None,
        }
    }
}

impl Verge {
    pub fn load() -> Self {
        let path = dirs::verge_yaml();
        match std::fs::read_to_string(&path) {
            Ok(s) => serde_yaml::from_str(&s).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    /// 配置文件路径
    pub fn path(&self) -> std::path::PathBuf {
        dirs::verge_yaml()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let s = serde_yaml::to_string(self)?;
        std::fs::write(dirs::verge_yaml(), s)?;
        Ok(())
    }

    pub fn effective_bypass(&self) -> String {
        if self.use_default_bypass {
            if self.system_proxy_bypass.is_empty() {
                DEFAULT_BYPASS.into()
            } else {
                format!("{};{}", DEFAULT_BYPASS, self.system_proxy_bypass)
            }
        } else {
            self.system_proxy_bypass.clone()
        }
    }

    /// external-controller 监听地址
    pub fn ec_addr(&self) -> String {
        if self.enable_external_controller { "0.0.0.0:9097".into() } else { "127.0.0.1:9097".into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProfileSelected {
    pub name: String,
    pub now: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProfileExtra {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub upload: i64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub download: i64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub total: i64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub expire: i64,
}

fn is_zero(v: &i64) -> bool { *v == 0 }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProfileOption {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_interval: Option<i64>, // 分钟
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_auto_update: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with_proxy: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub self_proxy: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_seconds: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub danger_accept_invalid_certs: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxies: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub groups: Option<String>,
    /// 保留原版 2.x 其余扩展字段
    #[serde(default, flatten, skip_serializing_if = "Option::is_none")]
    pub _rest: Option<serde_yaml::Mapping>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProfileItem {
    pub uid: String,
    #[serde(rename = "type")]
    pub typ: String, // remote | local | merge | script | ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<Vec<ProfileSelected>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<ProfileExtra>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<ProfileOption>,
}

impl ProfileItem {
    pub fn display_name(&self) -> String {
        self.name.clone().unwrap_or_else(|| self.file.clone().unwrap_or_else(|| self.uid.clone()))
    }
    pub fn is_profile(&self) -> bool { self.typ == "remote" || self.typ == "local" }
    pub fn file_path(&self) -> Option<PathBuf> {
        self.file.as_ref().map(|f| dirs::profiles_dir().join(f))
    }
}

/// 订阅索引（兼容原版 profiles.yaml）
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Profiles {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
    #[serde(default)]
    pub items: Vec<ProfileItem>,
}

impl Profiles {
    pub fn load() -> Self {
        match std::fs::read_to_string(dirs::profiles_yaml()) {
            Ok(s) => serde_yaml::from_str(&s).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let s = serde_yaml::to_string(self)?;
        std::fs::write(dirs::profiles_yaml(), s)?;
        Ok(())
    }

    pub fn get(&self, uid: &str) -> Option<&ProfileItem> {
        self.items.iter().find(|i| i.uid == uid)
    }
    pub fn get_mut(&mut self, uid: &str) -> Option<&mut ProfileItem> {
        self.items.iter_mut().find(|i| i.uid == uid)
    }
    pub fn current_item(&self) -> Option<&ProfileItem> {
        self.current.as_ref().and_then(|c| self.get(c))
    }
    pub fn current_item_mut(&mut self) -> Option<&mut ProfileItem> {
        let cur = self.current.clone()?;
        self.get_mut(&cur)
    }
    pub fn push(&mut self, item: ProfileItem) {
        self.items.push(item);
    }
}
