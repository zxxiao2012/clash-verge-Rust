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
}

#[derive(Debug, Clone, PartialEq)]
pub enum CoreStatus {
    Starting,
    Running(u32),
    Stopped,
    Failed(String),
}
