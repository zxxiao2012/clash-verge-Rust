pub mod connections;
pub mod home;
pub mod logs;
pub mod profiles;
pub mod proxies;
pub mod rules;
pub mod settings;
pub mod test;

use crate::app::App;
use egui::{Color32, RichText};

/// 通过 worker 应用 Verge 设置修改
pub fn apply_verge<F: FnOnce(&mut cv_core::model::Verge)>(app: &mut App, f: F) {
    let mut v = app.state.verge.clone();
    f(&mut v);
    app.send(crate::worker::Cmd::ApplyVerge(v));
}

/// 主题配色（对齐原版 Clash Verge Rev）
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,        // 页面背景
    pub panel: Color32,     // 卡片/面板
    pub node: Color32,      // 节点/内嵌条
    pub primary: Color32,   // 主色
    pub success: Color32,
    pub warning: Color32,
    pub error: Color32,
    pub secondary: Color32, // 深色模式强调文字
    pub text_dim: Color32,  // 次要文字
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: Color32::from_rgb(0x2E, 0x30, 0x3D),
            panel: Color32::from_rgb(0x28, 0x2A, 0x36),
            node: Color32::from_rgb(0x24, 0x25, 0x2F),
            primary: Color32::from_rgb(0x0A, 0x84, 0xFF),
            success: Color32::from_rgb(0x30, 0xD1, 0x58),
            warning: Color32::from_rgb(0xFF, 0x9F, 0x0A),
            error: Color32::from_rgb(0xFF, 0x45, 0x3A),
            secondary: Color32::from_rgb(0xFF, 0x9F, 0x0A),
            text_dim: Color32::from_rgb(0x9A, 0x9A, 0xA6),
        }
    } else {
        Palette {
            bg: Color32::from_rgb(0xF5, 0xF5, 0xF5),
            panel: Color32::WHITE,
            node: Color32::from_rgb(0xEE, 0xEE, 0xF2),
            primary: Color32::from_rgb(0x00, 0x7A, 0xFF),
            success: Color32::from_rgb(0x06, 0x94, 0x3D),
            warning: Color32::from_rgb(0xFF, 0x95, 0x00),
            error: Color32::from_rgb(0xFF, 0x3B, 0x30),
            secondary: Color32::from_rgb(0x00, 0x7A, 0xFF),
            text_dim: Color32::from_rgb(0x8E, 0x8E, 0x93),
        }
    }
}

/// 延迟分级着色（对齐原版: <250 绿 / 250-399 蓝 / >=400 橙 / 超时红）
pub fn delay_color(delay: u32, p: &Palette) -> Color32 {
    match delay {
        0 => p.text_dim,
        d if d < 250 => p.success,
        d if d < 400 => p.primary,
        d if d < 100_000 => p.warning,
        _ => p.error,
    }
}

pub fn fmt_ago(secs: i64) -> String {
    if secs < 0 {
        return "从未".into();
    }
    if secs < 60 {
        format!("{secs} 秒前")
    } else if secs < 3600 {
        format!("{} 分钟前", secs / 60)
    } else if secs < 86400 {
        format!("{} 小时前", secs / 3600)
    } else {
        format!("{} 天前", secs / 86400)
    }
}

pub fn fmt_speed(bps: f64) -> String {
    cv_core::util::fmt_speed(bps)
}

/// iOS 风格开关
pub fn switch(ui: &mut egui::Ui, on: bool, p: &Palette) -> egui::Response {
    let size = egui::vec2(40.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let visuals = ui.style().interact(&resp);
    let bg = if on { p.primary } else { visuals.bg_fill };
    let radius = rect.height() / 2.0;
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(radius as u8), bg);
    let circle_r = rect.height() / 2.0 - 3.0;
    let cx = if on { rect.right() - circle_r - 3.0 } else { rect.left() + circle_r + 3.0 };
    ui.painter()
        .circle_filled(egui::pos2(cx, rect.center().y), circle_r, Color32::WHITE);
    resp
}

/// 卡片容器
pub fn card(ui: &mut egui::Ui, p: &Palette, add: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    egui::Frame::NONE
        .fill(p.panel)
        .corner_radius(10)
        .inner_margin(egui::Margin::same(14))
        .outer_margin(egui::Margin {
            bottom: 8,
            ..Default::default()
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        })
        .response
}

/// 卡片头：彩色图标块 + 标题 + 右侧自定义内容
pub fn card_header(ui: &mut egui::Ui, icon: &str, title: &str, color: Color32, right: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(6), color);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            icon,
            egui::FontId::proportional(14.0),
            Color32::WHITE,
        );
        ui.label(RichText::new(title).size(15.0).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
    ui.add_space(8.0);
}

/// 代理组类型徽章颜色
pub fn type_label_color(typ: &str, p: &Palette) -> Color32 {
    match typ {
        "Selector" => p.primary,
        "URLTest" | "url-test" => p.success,
        "Fallback" | "fallback" => p.warning,
        "LoadBalance" | "load-balance" => Color32::from_rgb(0xBF, 0x5A, 0xF2),
        "Relay" | "relay" => Color32::from_rgb(0x64, 0xD2, 0xFF),
        _ => p.text_dim,
    }
}

pub fn type_label(typ: &str) -> String {
    match typ {
        "Selector" => "手动选择".into(),
        "URLTest" | "url-test" => "自动选择".into(),
        "Fallback" | "fallback" => "故障转移".into(),
        "LoadBalance" | "load-balance" => "负载均衡".into(),
        "Relay" | "relay" => "链式代理".into(),
        "Direct" => "直连".into(),
        "Reject" => "拒绝".into(),
        t => t.to_string(),
    }
}

/// 设置行：左侧标签+说明，右侧控件
pub fn setting_row(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    add_right: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(label).strong());
            if !hint.is_empty() {
                ui.label(RichText::new(hint).size(11.0).weak());
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add_right);
    });
    ui.add_space(6.0);
}

/// 更新对话框（有新版本时显示）
pub fn show_update_dialog(ctx: &egui::Context, app: &mut App) {
    if app.state.update_info.is_none() {
        return;
    }
    let dark = !matches!(app.state.verge.theme_mode.as_str(), "light");
    let p = palette(dark);
    egui::Window::new("发现新版本")
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            let info = app.state.update_info.as_ref().unwrap();
            ui.set_width(420.0);
            ui.label(
                RichText::new(format!("{}  →  {}", info.current, info.latest))
                    .size(17.0)
                    .strong(),
            );
            ui.add_space(6.0);
            if !info.notes.is_empty() {
                ui.label(RichText::new("更新日志").size(12.0).weak());
                egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                    ui.label(RichText::new(&info.notes).size(12.0).monospace());
                });
            }
            ui.add_space(6.0);

            // Windows：匹配当前架构的安装包一键静默安装
            #[cfg(windows)]
            {
                let arch = if std::env::consts::ARCH == "x86_64" { "x64" } else { "arm64" };
                let setup = info
                    .assets
                    .iter()
                    .find(|(n, _)| n.contains("setup.exe") && n.contains(arch))
                    .cloned();
                ui.horizontal(|ui| {
                    if ui.button("📥 下载并安装").clicked() {
                        if let Some((_, url)) = setup {
                            let url = url.clone();
                            app.state.update_info = None;
                            app.send(crate::worker::Cmd::DoUpdate { url });
                        } else {
                            app.state.update_info = None;
                            let _ = cv_core::util::open_url(
                                "https://github.com/zxxiao2012/clash-verge-cust/releases/latest",
                            );
                        }
                    }
                    if ui.button("稍后").clicked() {
                        app.state.update_info = None;
                    }
                });
            }
            #[cfg(not(windows))]
            {
                ui.label(RichText::new("请从发布页下载对应平台的安装包：").size(12.0).weak());
                for (name, url) in info.assets.iter().take(8) {
                    ui.hyperlink_to(name, url);
                }
                if ui.button("稍后").clicked() {
                    app.state.update_info = None;
                }
            }
        });
    let _ = p;
}
