use crate::worker::{CoreStatus, Event};
use chrono::Local;
use cv_core::clash_api::{ConnectionsSnapshot, ProxyItem, RuleItem};
use cv_core::model::{Profiles, Verge};
use serde_yaml::Value;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Home,
    Proxies,
    Profiles,
    Connections,
    Rules,
    Logs,
    Test,
    Settings,
}

#[derive(Clone, Copy, PartialEq)]
pub enum LogSource {
    Core,
    Clash,
}

#[derive(Clone, Copy, PartialEq)]
pub enum ConnSort {
    Default,
    UpSpeed,
    DownSpeed,
}

#[derive(Clone, PartialEq)]
pub enum SiteStatus {
    Pending,
    Ok(u32),
    Fail(String),
}

#[derive(Clone)]
pub struct LogLine {
    pub ts: String,
    pub level: String,
    pub src: LogSource,
    pub text: String,
}

#[derive(Default, Clone, PartialEq)]
pub struct EditorState {
    pub uid: String,
    pub name: String,
    pub content: String,
    pub dirty: bool,
}

pub struct State {
    pub inited: bool,
    pub page: Page,
    pub verge: Verge,
    pub profiles: Profiles,
    pub runtime: Option<Value>,
    pub proxies: BTreeMap<String, ProxyItem>,
    pub group_order: Vec<String>,
    pub conns: Option<ConnectionsSnapshot>,
    /// 每条连接的实时速率 (up, down) bytes/s
    pub conn_speeds: HashMap<String, (f64, f64)>,
    last_conn_totals: HashMap<String, (f64, f64)>,
    pub traffic_hist: VecDeque<(f64, f64)>,
    pub cur_speed: (f64, f64),
    pub logs: VecDeque<LogLine>,
    pub core_status: CoreStatus,
    pub core_version: String,
    pub toast: Option<(bool, String, std::time::Instant)>,
    pub testing_groups: HashSet<String>,
    pub testing_all: bool,
    pub editor: Option<EditorState>,
    pub search_proxies: String,
    pub search_conns: String,
    pub log_filter: String,
    pub auto_scroll: bool,
    pub log_paused: bool,
    pub log_desc: bool,
    pub search_logs: String,
    pub elevate_pending: bool,
    pub quitting: bool,
    // 规则页
    pub rules: Vec<RuleItem>,
    pub search_rules: String,
    // 测试页
    pub site_tests: Vec<(String, String, SiteStatus)>, // (名称, URL, 状态)
    pub site_testing: bool,
    // 连接页过滤
    pub conn_network: String, // all | tcp | udp
    pub conn_sort: ConnSort,
    pub conn_detail: Option<String>, // 选中的连接 id
    // 代理页
    pub proxy_sort_delay: bool,
    pub proxy_show_detail: bool,
    // 首页卡片开关对话框
    pub cards_dialog: bool,
    // 输入缓冲（egui 0.31 移除了 ui.data_mut 的便捷 API，放 State）
    pub import_url: String,
    pub import_name: String,
    pub import_desc: String,
    pub import_ua: String,
    pub import_interval: i64,
    pub show_import_opts: bool,
    pub rename_for: String,
    pub rename_buf: String,
    // 覆盖页
    pub dns_text: String,
    pub dns_editor: bool,
    pub search_settings: String,
    pub runtime_text: String,
    pub view_runtime: bool,
    // 更新检查
    pub update_info: Option<UpdateInfo>,
}

/// GitHub 更新信息
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub notes: String,
    pub assets: Vec<(String, String)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            page: Page::Home,
            verge: Verge::default(),
            profiles: Profiles::default(),
            runtime: None,
            proxies: BTreeMap::new(),
            group_order: Vec::new(),
            conns: None,
            conn_speeds: HashMap::new(),
            last_conn_totals: HashMap::new(),
            traffic_hist: VecDeque::new(),
            cur_speed: (0.0, 0.0),
            logs: VecDeque::new(),
            core_status: CoreStatus::Stopped,
            core_version: String::new(),
            toast: None,
            testing_groups: HashSet::new(),
            testing_all: false,
            editor: None,
            search_proxies: String::new(),
            search_conns: String::new(),
            log_filter: "all".into(),
            auto_scroll: true,
            log_paused: false,
            log_desc: true,
            search_logs: String::new(),
            elevate_pending: false,
            quitting: false,
            rules: Vec::new(),
            search_rules: String::new(),
            site_tests: default_sites()
                .into_iter()
                .map(|(n, u)| (n, u, SiteStatus::Pending))
                .collect(),
            site_testing: false,
            conn_network: "all".into(),
            conn_sort: ConnSort::Default,
            conn_detail: None,
            proxy_sort_delay: false,
            proxy_show_detail: false,
            cards_dialog: false,
            import_url: String::new(),
            import_name: String::new(),
            import_desc: String::new(),
            import_ua: String::new(),
            import_interval: 0,
            show_import_opts: false,
            rename_for: String::new(),
            rename_buf: String::new(),
            dns_text: String::new(),
            dns_editor: false,
            search_settings: String::new(),
            runtime_text: String::new(),
            view_runtime: false,
            update_info: None,
        }
    }
}

/// 测试页默认站点
pub fn default_sites() -> Vec<(String, String)> {
    vec![
        ("Google".into(), "https://www.google.com/generate_204".into()),
        ("GitHub".into(), "https://github.com".into()),
        ("YouTube".into(), "https://www.youtube.com/generate_204".into()),
        ("Netflix".into(), "https://www.netflix.com/title/80018499".into()),
        ("Disney+".into(), "https://www.disneyplus.com".into()),
        ("Spotify".into(), "https://www.spotify.com".into()),
        ("ChatGPT".into(), "https://chat.openai.com".into()),
        ("Cloudflare".into(), "https://www.cloudflare.com/cdn-cgi/trace".into()),
    ]
}

/// 首页可用卡片
pub const HOME_CARDS: [(&str, &str); 6] = [
    ("profile", "订阅卡片"),
    ("proxy", "当前代理"),
    ("network", "网络设置"),
    ("mode", "出站模式"),
    ("traffic", "流量统计"),
    ("clashinfo", "内核信息"),
];

impl State {
    pub fn dark_mode(&self) -> bool {
        !matches!(self.verge.theme_mode.as_str(), "light")
    }

    pub fn card_enabled(&self, key: &str) -> bool {
        self.verge.home_cards.is_empty() || self.verge.home_cards.iter().any(|c| c == key)
    }

    pub fn toast(&mut self, error: bool, msg: impl Into<String>) {
        self.toast = Some((error, msg.into(), std::time::Instant::now()));
    }

    pub fn push_log(&mut self, src: LogSource, level: String, text: String) {
        if self.log_paused {
            return;
        }
        self.logs.push_back(LogLine {
            ts: Local::now().format("%H:%M:%S").to_string(),
            level,
            src,
            text,
        });
        if self.logs.len() > 3000 {
            let drop_n = self.logs.len() - 3000;
            self.logs.drain(..drop_n);
        }
    }

    pub fn handle_event(&mut self, evt: Event) {
        match evt {
            Event::Init { verge, profiles, runtime } => {
                self.inited = true;
                self.verge = verge;
                self.profiles = profiles;
                self.runtime = runtime;
            }
            Event::VergeChanged(v) => self.verge = v,
            Event::ProfilesChanged(p) => self.profiles = p,
            Event::CoreStatus(s) => self.core_status = s,
            Event::CoreVersion(v) => self.core_version = v,
            Event::Rules(rules) => self.rules = rules,
            Event::SiteTest { name, ok, ms, err } => {
                if let Some(entry) = self.site_tests.iter_mut().find(|(n, _, _)| *n == name) {
                    entry.2 = if ok {
                        SiteStatus::Ok(ms)
                    } else {
                        SiteStatus::Fail(err.unwrap_or_else(|| "失败".into()))
                    };
                }
                if self.site_tests.iter().all(|(_, _, s)| !matches!(s, SiteStatus::Pending)) {
                    self.site_testing = false;
                }
            }
            Event::CoreLog(line) => {
                let level = line
                    .split(|c: char| c == ' ' || c == '[' || c == ']')
                    .find(|s| matches!(*s, "info" | "warn" | "error" | "debug" | "warning"))
                    .unwrap_or("info")
                    .to_string();
                self.push_log(LogSource::Core, level, line);
            }
            Event::ClashLog { level, payload } => {
                self.push_log(LogSource::Clash, level.to_lowercase(), payload);
            }
            Event::ProxiesSnapshot { order, proxies } => {
                self.group_order = order;
                self.proxies = proxies;
            }
            Event::Connections(c) => {
                let prev = self.conns.as_ref();
                let d_up = (c.upload_total as f64 - prev.map(|p| p.upload_total as f64).unwrap_or(0.0)).max(0.0);
                let d_down = (c.download_total as f64 - prev.map(|p| p.download_total as f64).unwrap_or(0.0)).max(0.0);
                self.cur_speed = (d_up, d_down);
                // 每连接速率（前后快照差值）
                let mut speeds = HashMap::new();
                let mut totals = HashMap::new();
                for conn in &c.connections {
                    totals.insert(conn.id.clone(), (conn.upload, conn.download));
                    if let Some((pu, pd)) = self.last_conn_totals.get(&conn.id) {
                        speeds.insert(conn.id.clone(), ((conn.upload - pu).max(0.0), (conn.download - pd).max(0.0)));
                    }
                }
                self.conn_speeds = speeds;
                self.last_conn_totals = totals;
                self.conns = Some(c);
            }
            Event::Traffic { up, down } => {
                self.cur_speed = (up, down);
                self.traffic_hist.push_back((up, down));
                if self.traffic_hist.len() > 150 {
                    self.traffic_hist.pop_front();
                }
            }
            Event::DelayTesting { group, running } => match group {
                Some(g) => {
                    if running {
                        self.testing_groups.insert(g);
                    } else {
                        self.testing_groups.remove(&g);
                    }
                }
                None => self.testing_all = running,
            },
            Event::Toast { error, msg } => self.toast(error, msg),
            Event::AskElevateTun => {
                self.elevate_pending = true;
                self.toast(false, "TUN 模式需要管理员权限，请在主页点击\"重启为管理员\"");
            }
            Event::UpdateInfo { current, latest, notes, assets } => match latest {
                Some(latest) => {
                    self.update_info = Some(UpdateInfo { current, latest, notes, assets });
                }
                None => {
                    self.toast(false, format!("已是最新版本（{current}）"));
                }
            },
            Event::ServiceChanged => {
                self.toast(false, "服务模式状态已变化，重启内核后生效");
            }
        }
    }
}
