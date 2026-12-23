use crate::app::App;
use egui::{Color32, RichText};

fn rule_proxy_color(proxy: &str, p: &crate::ui::Palette) -> Color32 {
    match proxy {
        "REJECT" | "REJECT-DROP" => p.error,
        "DIRECT" => p.success,
        _ => {
            // 目标名哈希五色（对齐原版五彩目标列）
            let hash = proxy.bytes().map(|b| b as usize).sum::<usize>();
            [
                Color32::from_rgb(0xBF, 0x5A, 0xF2),
                Color32::from_rgb(0x64, 0xD2, 0xFF),
                Color32::from_rgb(0xFF, 0xD6, 0x0A),
                Color32::from_rgb(0xFF, 0x9F, 0x0A),
                Color32::from_rgb(0x30, 0xD1, 0x58),
            ][hash % 5]
        }
    }
}

pub fn show(ui: &mut egui::Ui, app: &mut App) {
    let p = crate::ui::palette(app.state.dark_mode());
    let dark = app.state.dark_mode();

    ui.horizontal(|ui| {
        ui.label(RichText::new("规则").size(20.0).strong());
        ui.label(
            RichText::new(format!("{} 条", app.state.rules.len()))
                .size(12.0)
                .color(p.text_dim),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let search = egui::TextEdit::singleline(&mut app.state.search_rules)
                .hint_text("搜索规则 (payload / 类型 / 目标)")
                .desired_width(240.0);
            ui.add(search);
        });
    });
    ui.add_space(6.0);

    let search = app.state.search_rules.to_lowercase();
    let dark2 = dark;
    let p2 = p;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (idx, rule) in app.state.rules.iter().enumerate() {
                let hit = search.is_empty()
                    || rule.payload.to_lowercase().contains(&search)
                    || rule.rule_type.to_lowercase().contains(&search)
                    || rule.proxy.to_lowercase().contains(&search);
                if !hit {
                    continue;
                }
                egui::Frame::NONE
                    .fill(if dark2 { Color32::from_rgb(0x24, 0x25, 0x2F) } else { Color32::WHITE })
                    .corner_radius(6)
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .outer_margin(egui::Margin {
                        bottom: 4,
                        ..Default::default()
                    })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{}", idx + 1))
                                    .size(11.0)
                                    .color(p2.text_dim)
                                    .monospace(),
                            );
                            ui.label(
                                RichText::new(&rule.payload)
                                    .size(13.0)
                                    .strong()
                                    .monospace(),
                            );
                            ui.label(
                                RichText::new(&rule.rule_type)
                                    .size(11.0)
                                    .color(p2.text_dim),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(&rule.proxy)
                                            .size(12.0)
                                            .color(rule_proxy_color(&rule.proxy, &p2)),
                                    );
                                },
                            );
                        });
                    });
            }
            if app.state.rules.is_empty() {
                ui.label(
                    RichText::new("暂无规则数据（等待内核响应 /rules）")
                        .color(p2.text_dim),
                );
            }
        });
}
