use crate::state::State;
use cv_core::util::fmt_speed;
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use std::collections::VecDeque;
use tray_icon::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Clone, Debug)]
pub enum TrayAction {
    Show,
    Quit,
    ToggleSysProxy,
    ToggleTun,
    SetMode(String),
    SelectProfile(String),
    SelectProxy { group: String, node: String },
    TestAll,
    RestartCore,
    RestartApp,
    CloseAllConnections,
    OpenDir(String),
}

pub static QUEUE: Lazy<Mutex<VecDeque<TrayAction>>> = Lazy::new(|| Mutex::new(VecDeque::new()));

/// 全局事件处理器（tray-icon 要求在主线程初始化前注册）
pub fn init_handlers() {
    MenuEvent::set_event_handler(Some(|e: MenuEvent| {
        let id = e.id().as_ref().to_string();
        let action = match id.as_str() {
            "show" => TrayAction::Show,
            "quit" => TrayAction::Quit,
            "sysproxy" => TrayAction::ToggleSysProxy,
            "tun" => TrayAction::ToggleTun,
            "mode.rule" => TrayAction::SetMode("rule".into()),
            "mode.global" => TrayAction::SetMode("global".into()),
            "mode.direct" => TrayAction::SetMode("direct".into()),
            "testall" => TrayAction::TestAll,
            "restartcore" => TrayAction::RestartCore,
            "restartapp" => TrayAction::RestartApp,
            "closeall" => TrayAction::CloseAllConnections,
            "dir:app" => TrayAction::OpenDir("app".into()),
            "dir:core" => TrayAction::OpenDir("core".into()),
            "dir:logs" => TrayAction::OpenDir("logs".into()),
            other => {
                if let Some(uid) = other.strip_prefix("prof:") {
                    TrayAction::SelectProfile(uid.to_string())
                } else if let Some(sel) = other.strip_prefix("sel:") {
                    match sel.split_once('\u{1F}') {
                        Some((g, n)) => TrayAction::SelectProxy {
                            group: g.to_string(),
                            node: n.to_string(),
                        },
                        None => return,
                    }
                } else {
                    return;
                }
            }
        };
        QUEUE.lock().push_back(action);
    }));
    TrayIconEvent::set_event_handler(Some(|e: TrayIconEvent| {
        if let TrayIconEvent::DoubleClick { .. } = e {
            QUEUE.lock().push_back(TrayAction::Show);
        }
    }));
}

/// 托盘代理子菜单数据（由 app 每帧收集）
pub struct TrayGroup {
    pub name: String,
    pub selectable: bool,
    pub nodes: Vec<String>,
}

pub struct Tray {
    icon: TrayIcon,
}

impl Tray {
    pub fn build() -> anyhow::Result<Self> {
        let img = crate::icon::app_icon_image();
        let icon = tray_icon::Icon::from_rgba(img.rgba, img.width as u32, img.height as u32)?;
        let menu = build_menu(false, false, "rule", None, &[], &[], env!("CARGO_PKG_VERSION"))?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Clash Verge Rust")
            .with_icon(icon)
            .build()?;
        Ok(Self { icon: tray })
    }

    /// 每帧根据状态刷新菜单/图标/提示
    pub fn update(&self, state: &State) {
        static LAST: Lazy<Mutex<TrayKey>> = Lazy::new(|| Mutex::new(TrayKey::default()));

        let profiles: Vec<(String, String)> = state
            .profiles
            .items
            .iter()
            .filter(|i| i.is_profile())
            .map(|i| (i.uid.clone(), i.name.clone().unwrap_or_else(|| i.uid.clone())))
            .collect();

        // 收集组数据（仅 Selector 组可点，节点取前 30）
        let groups: Vec<TrayGroup> = state
            .group_order
            .iter()
            .filter_map(|g| state.proxies.get_key_value(g))
            .map(|(name, p)| TrayGroup {
                name: name.clone(),
                selectable: p.selectable(),
                nodes: p.all.iter().take(30).cloned().collect(),
            })
            .filter(|g| !g.nodes.is_empty())
            .collect();

        let key = TrayKey {
            sysproxy: state.verge.enable_system_proxy,
            tun: state.verge.enable_tun_mode,
            mode: state.verge.clash_mode.clone(),
            current: state.profiles.current.clone().unwrap_or_default(),
            profiles,
            groups: groups
                .iter()
                .map(|g| (g.name.clone(), g.selectable, g.nodes.clone()))
                .collect(),
        };
        {
            let mut last = LAST.lock();
            if *last != key {
                *last = key.clone();
                if let Ok(menu) = build_menu(
                    key.sysproxy,
                    key.tun,
                    &key.mode,
                    Some(&key.current),
                    &key.profiles,
                    &groups,
                    env!("CARGO_PKG_VERSION"),
                ) {
                    let _ = self.icon.set_menu(Some(Box::new(menu)));
                }
            }
        }
        let (up, down) = state.cur_speed;
        let tip = format!("Clash Verge Rust\n↑ {} ↓ {}", fmt_speed(up), fmt_speed(down));
        let _ = self.icon.set_tooltip(Some(&tip));
        let img = crate::icon::tray_image(state.verge.enable_system_proxy, state.verge.enable_tun_mode);
        let _ = self.icon.set_icon(Some(img));
    }
}

#[derive(Default, Clone, PartialEq)]
struct TrayKey {
    sysproxy: bool,
    tun: bool,
    mode: String,
    current: String,
    profiles: Vec<(String, String)>,
    groups: Vec<(String, bool, Vec<String>)>,
}

fn build_menu(
    sysproxy_on: bool,
    tun_on: bool,
    mode: &str,
    current: Option<&str>,
    profiles: &[(String, String)],
    groups: &[TrayGroup],
    version: &str,
) -> anyhow::Result<Menu> {
    let menu = Menu::new();

    // 打开面板
    menu.append(&MenuItem::with_id("show", "打开面板", true, None))?;
    menu.append(&PredefinedMenuItem::separator())?;

    // 出站模式
    let mode_items: Vec<CheckMenuItem> = ["rule", "global", "direct"]
        .iter()
        .map(|m| {
            let label = match *m {
                "rule" => "规则模式",
                "global" => "全局模式",
                _ => "直连模式",
            };
            CheckMenuItem::with_id(format!("mode.{m}"), label, true, *m == mode, None)
        })
        .collect();
    let mode_refs: Vec<&dyn IsMenuItem> = mode_items.iter().map(|i| i as &dyn IsMenuItem).collect();
    menu.append(&Submenu::with_items("出站模式", true, &mode_refs)?)?;

    // 配置子菜单
    if !profiles.is_empty() {
        let prof_items: Vec<CheckMenuItem> = profiles
            .iter()
            .take(10)
            .map(|(uid, name)| {
                CheckMenuItem::with_id(
                    format!("prof:{uid}"),
                    name.clone(),
                    true,
                    Some(uid.as_str()) == current,
                    None,
                )
            })
            .collect();
        let prof_refs: Vec<&dyn IsMenuItem> =
            prof_items.iter().map(|i| i as &dyn IsMenuItem).collect();
        menu.append(&Submenu::with_items("配置", true, &prof_refs)?)?;
    }

    // 代理子菜单（组 → 节点孙菜单，仅手动选择组可点）
    let proxy_groups: Vec<&TrayGroup> = groups.iter().take(12).collect();
    if !proxy_groups.is_empty() {
        let mut group_menus: Vec<Submenu> = Vec::new();
        for g in &proxy_groups {
            let node_items: Vec<MenuItem> = g
                .nodes
                .iter()
                .map(|n| MenuItem::with_id(format!("sel:{}\u{1F}{}", g.name, n), n.clone(), g.selectable, None))
                .collect();
            let node_refs: Vec<&dyn IsMenuItem> =
                node_items.iter().map(|i| i as &dyn IsMenuItem).collect();
            group_menus.push(Submenu::with_items(&g.name, true, &node_refs)?);
        }
        let group_refs: Vec<&dyn IsMenuItem> =
            group_menus.iter().map(|i| i as &dyn IsMenuItem).collect();
        menu.append(&Submenu::with_items("代理", true, &group_refs)?)?;
    }

    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&CheckMenuItem::with_id("sysproxy", "系统代理", true, sysproxy_on, None))?;
    menu.append(&CheckMenuItem::with_id("tun", "TUN 模式", true, tun_on, None))?;

    // 打开目录子菜单
    let dir_items: Vec<MenuItem> = vec![
        MenuItem::with_id("dir:app", "配置目录", true, None),
        MenuItem::with_id("dir:core", "内核目录", true, None),
        MenuItem::with_id("dir:logs", "日志目录", true, None),
    ];
    let dir_refs: Vec<&dyn IsMenuItem> = dir_items.iter().map(|i| i as &dyn IsMenuItem).collect();
    menu.append(&Submenu::with_items("打开目录", true, &dir_refs)?)?;

    // 更多子菜单
    let more_items: Vec<MenuItem> = vec![
        MenuItem::with_id("closeall", "关闭所有连接", true, None),
        MenuItem::with_id("restartcore", "重启内核", true, None),
        MenuItem::with_id("restartapp", "重启应用", true, None),
        MenuItem::with_id("ver", format!("版本 {version}"), false, None),
    ];
    let more_refs: Vec<&dyn IsMenuItem> = more_items.iter().map(|i| i as &dyn IsMenuItem).collect();
    menu.append(&Submenu::with_items("更多", true, &more_refs)?)?;

    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&MenuItem::with_id("quit", "退出", true, None))?;
    Ok(menu)
}

/// 二次启动时聚焦已有窗口
#[cfg(windows)]
pub fn focus_existing() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, SW_SHOW, ShowWindow};
    unsafe {
        let title: Vec<u16> = "Clash Verge Rust\0".encode_utf16().collect();
        let hwnd = FindWindowW(title.as_ptr(), std::ptr::null());
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(windows))]
pub fn focus_existing() {}
