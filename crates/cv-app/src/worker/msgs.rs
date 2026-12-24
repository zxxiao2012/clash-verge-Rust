use cv_core::clash_api::{ConnectionsSnapshot, ProxyItem, RuleItem};
use cv_core::model::{Profiles, Verge};
use serde_yaml::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// GUI → 后台命令
pub enum Cmd {
    /// 应用新的完整设置
    ApplyVerge(Verge),
    SelectProfile(String),
    ImportUrl { name: String, url: String, desc: Option<String>, user_agent: Option<String>, interval: Option<i64> },
    ImportFile { path: PathBuf, name: Option<String> },
    CreateLocal { name: String },
    CreateItem { kind: String, name: String, for_uid: Option<String> }, // merge/script 伴生条目
    UpdateProfile(String),
    UpdateAllProfiles,
    DeleteProfile(String),
    RenameProfile { uid: String, name: String },
    SetDesc { uid: String, desc: String },
    ReorderProfile { uid: String, up: bool },
    SetUpdateInterval { uid: String, minutes: i64 },
    SaveProfileFile { uid: String, content: String },
    SelectProxy { group: String, name: String },
    TestGroupDelay(Option<String>),
    TestSite { name: String, url: String },
    SaveDnsConfig { content: String },
    CloseConnection(String),
    CloseAllConnections,
    RestartCore,
    ReactivateProfile,
    CopyKernelFromInstalled,
    ImportFromInstalled,
    /// Windows UWP 回环解除（全部 AppX 包）
    UwpLoopback,
    /// 本地备份/恢复（zip）
    BackupLocal { path: PathBuf },
    RestoreLocal { path: PathBuf },
    /// WebDAV 备份/恢复/连通测试
    WebdavTest,
    WebdavBackup,
    WebdavRestore,
    /// 检查 GitHub 新版本
    CheckUpdate,
    /// 下载并运行更新（Windows：静默安装后退出；其他平台打开发布页）
    DoUpdate { url: String },
    /// 安装/卸载服务模式（Windows，需管理员）
    InstallService,
    UninstallService,
    Quit,
}

/// 后台 → GUI 事件
pub enum Event {
    Init { verge: Verge, profiles: Profiles, runtime: Option<Value> },
    VergeChanged(Verge),
    ProfilesChanged(Profiles),
    CoreStatus(CoreStatus),
    CoreVersion(String),
    CoreLog(String),
    ClashLog { level: String, payload: String },
    ProxiesSnapshot { order: Vec<String>, proxies: BTreeMap<String, ProxyItem> },
    Connections(ConnectionsSnapshot),
    Rules(Vec<RuleItem>),
    Traffic { up: f64, down: f64 },
    DelayTesting { group: Option<String>, running: bool },
    SiteTest { name: String, ok: bool, ms: u32, err: Option<String> },
    Toast { error: bool, msg: String },
    AskElevateTun,
    /// 更新检查结果（latest 为 None 表示已是最新）
    UpdateInfo {
        current: String,
        latest: Option<String>,
        notes: String,
        assets: Vec<(String, String)>,
    },
    /// 服务模式状态变化（安装/卸载后提示重载）
    ServiceChanged,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CoreStatus {
    Starting,
    Running(u32),
    Stopped,
    Failed(String),
}
