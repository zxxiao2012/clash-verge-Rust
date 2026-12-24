use crate::state::{Page, State};
use crate::tray::{Tray, TrayAction, QUEUE};
use crate::ui;
use eframe::egui;
use egui::{Color32, ViewportCommand};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use std::sync::mpsc::{Receiver, Sender};

/// 热键槽位 → 托盘动作映射（热键线程查询）
static HOTKEY_SLOTS: Lazy<Mutex<Vec<(u32, u8)>>> = Lazy::new(|| Mutex::new(Vec::new()));

pub struct App {
    pub state: State,
    pub cmd_tx: Sender<Cmd>,
    pub evt_rx: Receiver<Event>,
    pub tray: Option<Tray>,
    pub elevated: bool,
    pub auto_tun_pending: bool,
    pub silent_start_done: bool,
    hotkey_manager: Option<global_hotkey::GlobalHotKeyManager>,
    hotkeys: Vec<global_hotkey::hotkey::HotKey>,
    hotkey_thread_started: bool,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        cmd_tx: Sender<Cmd>,
        evt_rx: Receiver<Event>,
        elevated: bool,
        auto_tun: bool,
    ) -> Self {
        crate::fonts::install(&cc.egui_ctx);
        let tray = Tray::build().ok();
        let mut state = State::default();
        state.verge = cv_core::model::Verge::default();
        Self {
            state,
            cmd_tx,
            evt_rx,
            tray,
            elevated,
            auto_tun_pending: auto_tun,
            silent_start_done: false,
            hotkey_manager: None,
            hotkeys: Vec::new(),
            hotkey_thread_started: false,
        }
    }

    pub fn send(&self, cmd: Cmd) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn apply_verge<F: FnOnce(&mut cv_core::model::Verge)>(&mut self, f: F) {
        let mut v = self.state.verge.clone();
        f(&mut v);
        self.send(Cmd::ApplyVerge(v));
    }

    fn handle_tray_actions(&mut self, ctx: &egui::Context) {
        loop {
            let action = { QUEUE.lock().pop_front() };
            let Some(action) = action else { break };
            match action {
                TrayAction::Show => {
                    self.state.quitting = false;
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                TrayAction::Quit => {
                    self.state.quitting = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                TrayAction::ToggleSysProxy => {
                    let on = !self.state.verge.enable_system_proxy;
                    self.apply_verge(move |v| v.enable_system_proxy = on);
                }
                TrayAction::ToggleTun => {
                    let on = !self.state.verge.enable_tun_mode;
                    self.apply_verge(move |v| v.enable_tun_mode = on);
                }
                TrayAction::SetMode(m) => {
                    self.apply_verge(move |v| v.clash_mode = m);
                }
                TrayAction::SelectProfile(uid) => {
                    self.send(Cmd::SelectProfile(uid));
                }
                TrayAction::SelectProxy { group, node } => {
                    self.send(Cmd::SelectProxy { group, name: node });
                }
                TrayAction::TestAll => {
                    self.send(Cmd::TestGroupDelay(None));
                }
                TrayAction::CloseAllConnections => {
                    self.send(Cmd::CloseAllConnections);
                }
                TrayAction::RestartCore => {
                    self.send(Cmd::RestartCore);
                }
                TrayAction::RestartApp => {
                    // 重启应用: 退出后由外部启动——这里直接以退出代替（纯 Rust 无自重启服务）
                    let exe = std::env::current_exe().ok();
                    self.state.quitting = true;
                    if let Some(exe) = exe {
                        let _ = std::process::Command::new(exe).spawn();
                    }
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                TrayAction::OpenDir(kind) => {
                    let dir = match kind.as_str() {
                        "core" => cv_core::dirs::locate_core(self.state.verge.core_path.as_deref())
                            .and_then(|p| p.parent().map(|d| d.to_path_buf())),
                        "logs" => Some(cv_core::dirs::logs_dir()),
                        _ => Some(cv_core::dirs::app_dir()),
                    };
                    if let Some(d) = dir {
                        let _ = cv_core::util::open_in_explorer(&d);
                    }
                }
            }
        }
    }
}

/// 主题（对齐原版配色）
fn apply_theme(ctx: &egui::Context, mode: &str) {
    let dark = !matches!(mode, "light");
    let p = ui::palette(dark);
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.faint_bg_color = p.node;
    v.extreme_bg_color = p.node;
    v.code_bg_color = p.node;
    v.hyperlink_color = p.primary;
    v.override_text_color = None;
    v.widgets.inactive.bg_fill = p.node;
    v.widgets.inactive.bg_stroke = egui::Stroke::NONE;
    v.widgets.inactive.fg_stroke.color = if dark { Color32::from_rgb(0xE0, 0xE0, 0xE8) } else { Color32::BLACK };
    v.widgets.hovered.bg_fill = p.primary.linear_multiply(0.25);
    v.widgets.active.bg_fill = p.primary.linear_multiply(0.45);
    v.selection.bg_fill = p.primary;
    ctx.set_visuals(v);
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 事件驱动 + 周期重绘
        ctx.request_repaint_after(std::time::Duration::from_millis(300));

        // 窗口关闭请求：close_to_tray 时隐藏到托盘而非退出
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested {
            if self.state.verge.close_to_tray && !self.state.quitting {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            } else {
                self.state.quitting = true;
            }
        }

        // 处理 worker 事件
        while let Ok(evt) = self.evt_rx.try_recv() {
            let is_verge_evt = matches!(evt, Event::VergeChanged(_));
            let is_init_evt = matches!(evt, Event::Init { .. });
            self.state.handle_event(evt);
            if is_init_evt || is_verge_evt {
                self.rebuild_hotkeys();
            }
        }

        // 更新对话框
        ui::show_update_dialog(ctx, self);

        // 托盘动作
        self.handle_tray_actions(ctx);

        // 首次 Init 后的自动动作
        if self.state.inited && !self.silent_start_done {
            self.silent_start_done = true;
            if self.state.verge.enable_silent_start {
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            }
            if self.auto_tun_pending && !self.elevated {
                // 普通启动带 --enable-tun：忽略（需管理员）
                self.auto_tun_pending = false;
            }
            if self.elevated && self.auto_tun_pending {
                self.auto_tun_pending = false;
                self.apply_verge(|v| v.enable_tun_mode = true);
            }
        }

        // 主题
        apply_theme(ctx, &self.state.verge.theme_mode);
        let dark = !matches!(self.state.verge.theme_mode.as_str(), "light");
        let p = ui::palette(dark);

        // 托盘刷新
        if let Some(tray) = &self.tray {
            tray.update(&self.state);
        }

        // ===== 左侧导航栏（对齐原版 200px 侧栏）=====
        let sel_page = self.state.page;
        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(200.0)
            .frame(egui::Frame::NONE.fill(p.bg).inner_margin(egui::Margin::same(10)))
            .show(ctx, |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, egui::CornerRadius::same(8), p.primary);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "⚡",
                        egui::FontId::proportional(16.0),
                        Color32::WHITE,
                    );
                    ui.label(egui::RichText::new("Clash Verge Cust").size(15.0).strong());
                });
                ui.add_space(12.0);

                let items: [(Page, &str, &str); 8] = [
                    (Page::Home, "首页", "🏠"),
                    (Page::Proxies, "代理", "🛡"),
                    (Page::Profiles, "订阅", "📄"),
                    (Page::Connections, "连接", "🔗"),
                    (Page::Rules, "规则", "📏"),
                    (Page::Logs, "日志", "📝"),
                    (Page::Test, "测试", "🧪"),
                    (Page::Settings, "设置", "⚙"),
                ];
                for (page, label, icon) in items {
                    let selected = sel_page == page;
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 38.0), egui::Sense::click());
                    if selected {
                        ui.painter().rect_filled(rect, egui::CornerRadius::same(8), p.node);
                        // 左侧选中竖条
                        ui.painter().rect_filled(
                            egui::Rect::from_min_max(egui::pos2(rect.left() + 4.0, rect.top() + 7.0), egui::pos2(rect.left() + 7.0, rect.bottom() - 7.0)),
                            egui::CornerRadius::same(2),
                            p.primary,
                        );
                    }
                    let text_color = if selected { p.primary } else { p.text_dim };
                    ui.painter().text(
                        egui::pos2(rect.left() + 16.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        icon,
                        egui::FontId::proportional(15.0),
                        text_color,
                    );
                    ui.painter().text(
                        egui::pos2(rect.left() + 42.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        label,
                        egui::FontId::proportional(14.0),
                        text_color,
                    );
                    if resp.clicked() {
                        self.state.page = page;
                    }
                }

                // 底部流量挂件：↑↓ 速率 + 内存 + 双曲线
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    egui::Frame::NONE
                        .fill(p.node)
                        .corner_radius(8)
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            let (up, down) = self.state.cur_speed;
                            let mem = self.state.conns.as_ref().map(|c| c.memory).unwrap_or(0.0);
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("↑").size(12.0).color(p.primary));
                                ui.label(egui::RichText::new(crate::ui::fmt_speed(up)).size(12.0));
                            });
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("↓").size(12.0).color(p.success));
                                ui.label(egui::RichText::new(crate::ui::fmt_speed(down)).size(12.0));
                            });
                            ui.label(
                                egui::RichText::new(format!("内存 {}", cv_core::util::fmt_bytes(mem as f64)))
                                    .size(11.0)
                                    .color(p.text_dim),
                            );
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(160.0, 34.0), egui::Sense::hover());
                            let hist: Vec<(f64, f64)> = self.state.traffic_hist.iter().copied().collect();
                            let max_v = hist.iter().map(|(u, d)| u.max(*d)).fold(1.0_f64, f64::max);
                            let n = hist.len().max(2);
                            let draw_curve = |ui: &mut egui::Ui, pick: &dyn Fn(&(f64, f64)) -> f64, color| {
                                let points: Vec<egui::Pos2> = (0..n)
                                    .map(|i| {
                                        let t = i as f32 / (n as f32 - 1.0);
                                        let v = hist.get(i).map(pick).unwrap_or(0.0) / max_v;
                                        egui::pos2(
                                            rect.left() + t * rect.width(),
                                            rect.bottom() - (v as f32 * 0.9 + 0.05) * rect.height(),
                                        )
                                    })
                                    .collect();
                                ui.painter().add(egui::Shape::line(points, egui::Stroke::new(1.5, color)));
                            };
                            draw_curve(ui, &|x: &(f64, f64)| x.0, p.primary);
                            draw_curve(ui, &|x: &(f64, f64)| x.1, p.success);
                        });
                });
            });

        // 编辑器全屏覆盖
        let editor_open = self.state.editor.is_some();

        if !editor_open {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(p.bg).inner_margin(egui::Margin::same(14)))
                .show(ctx, |ui| {
                    if !self.state.inited {
                        ui.centered_and_justified(|ui| ui.label("初始化中…"));
                        return;
                    }
                    match self.state.page {
                        Page::Home => ui::home::show(ui, self),
                        Page::Proxies => ui::proxies::show(ui, self),
                        Page::Profiles => ui::profiles::show(ui, self),
                        Page::Connections => ui::connections::show(ui, self),
                        Page::Rules => ui::rules::show(ui, self),
                        Page::Logs => ui::logs::show(ui, self),
                        Page::Test => ui::test::show(ui, self),
                        Page::Settings => ui::settings::show(ui, self),
                    }
                });
        }

        if editor_open {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui::profiles::show_editor(ui, self);
            });
        }

        // Toast 覆盖层
        show_toast(ctx, &mut self.state);
    }
}

fn show_toast(ctx: &egui::Context, state: &mut State) {
    let Some((error, msg, since)) = state.toast.clone() else { return };
    if since.elapsed().as_secs() > 3 {
        state.toast = None;
        return;
    }
    let layer_id = egui::LayerId::new(egui::Order::Foreground, "toast".into());
    let screen = ctx.screen_rect();
    let width = 360.0;
    let pos = egui::pos2(screen.right() - width - 20.0, screen.top() + 20.0);
    let rect = egui::Rect::from_min_size(pos, egui::vec2(width, 40.0));
    let p = ui::palette(!matches!(state.verge.theme_mode.as_str(), "light"));
    let fill = if error { p.error } else { p.success };
    ctx.layer_painter(layer_id).rect_filled(rect, egui::CornerRadius::same(6), fill);
    let painter = ctx.layer_painter(layer_id);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        msg,
        egui::FontId::proportional(14.0),
        Color32::WHITE,
    );
}

/// 供 UI 模块使用的共享方法
impl App {
    pub fn save_editor(&mut self) {
        let Some(ed) = self.state.editor.clone() else { return };
        self.send(Cmd::SaveProfileFile { uid: ed.uid, content: ed.content.clone() });
        self.state.editor = None;
    }

    /// 按 verge 设置重建全局热键（槽位 0=系统代理 1=TUN 2=显示窗口）
    pub fn rebuild_hotkeys(&mut self) {
        use global_hotkey::hotkey::HotKey;
        use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

        if self.hotkey_manager.is_none() {
            self.hotkey_manager = GlobalHotKeyManager::new().ok();
        }
        let Some(manager) = self.hotkey_manager.as_ref() else { return };

        // 事件转发线程（只启动一次）：热键 → 托盘动作队列
        if !self.hotkey_thread_started {
            self.hotkey_thread_started = true;
            std::thread::spawn(|| {
                let recv = GlobalHotKeyEvent::receiver();
                loop {
                    if let Ok(ev) = recv.recv() {
                        if ev.state() != HotKeyState::Pressed {
                            continue;
                        }
                        let id = ev.id();
                        let slot = HOTKEY_SLOTS
                            .lock()
                            .iter()
                            .find(|(hid, _)| *hid == id)
                            .map(|(_, s)| *s);
                        let action = match slot {
                            Some(0) => Some(TrayAction::ToggleSysProxy),
                            Some(1) => Some(TrayAction::ToggleTun),
                            Some(2) => Some(TrayAction::Show),
                            _ => None,
                        };
                        if let Some(a) = action {
                            QUEUE.lock().push_back(a);
                        }
                    }
                }
            });
        }

        // 注销旧的
        for hk in self.hotkeys.drain(..) {
            let _ = manager.unregister(hk);
        }
        HOTKEY_SLOTS.lock().clear();

        let defs: [(Option<String>, u8); 3] = [
            (self.state.verge.hotkey_sysproxy.clone(), 0),
            (self.state.verge.hotkey_tun.clone(), 1),
            (self.state.verge.hotkey_window.clone(), 2),
        ];
        for (text, slot) in defs {
            let Some(text) = text else { continue };
            let t = text.trim();
            if t.is_empty() {
                continue;
            }
            match t.parse::<HotKey>() {
                Ok(hk) => match manager.register(hk) {
                    Ok(()) => {
                        HOTKEY_SLOTS.lock().push((hk.id(), slot));
                        self.hotkeys.push(hk);
                    }
                    Err(e) => {
                        self.state.toast(true, format!("注册热键 {t} 失败: {e}"));
                    }
                },
                Err(e) => {
                    self.state.toast(true, format!("热键 {t} 无法解析: {e}"));
                }
            }
        }
    }
}

use crate::worker::{Cmd, Event};
