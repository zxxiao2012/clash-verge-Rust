use crate::app::App;
use crate::state::State;
use crate::ui::{card, delay_color, palette, type_label, type_label_color, Palette};
use crate::worker::Cmd;
use egui::{Color32, RichText};

enum Act {
    SetMode(String),
    SelectProxy { group: String, node: String },
    TestGroup(String),
    TestAll,
}

pub fn show(ui: &mut egui::Ui, app: &mut App) {
    let p = palette(app.state.dark_mode());
    let mut acts: Vec<Act> = Vec::new();

    // 页头: 模式按钮组 + 搜索 + 工具
    ui.horizontal(|ui| {
        let s = &app.state;
        for (key, label) in [("rule", "规则"), ("global", "全局"), ("direct", "直连")] {
            let selected = s.verge.clash_mode == key;
            let btn = egui::Button::new(
                RichText::new(label).color(if selected { Color32::WHITE } else { p.text_dim }),
            )
            .fill(if selected { p.primary } else { Color32::TRANSPARENT });
            if ui.add(btn).clicked() {
                acts.push(Act::SetMode(key.to_string()));
            }
        }
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut app.state.search_proxies)
                .hint_text("搜索节点")
                .desired_width(150.0),
        );
        if app.state.testing_all {
            ui.add(egui::Spinner::new());
        } else if ui.button("⚡ 测速全部").clicked() {
            acts.push(Act::TestAll);
        }
        let mut sort_delay = app.state.proxy_sort_delay;
        ui.checkbox(&mut sort_delay, "延迟排序").changed().then(|| {
            app.state.proxy_sort_delay = sort_delay;
        });
        let mut detail = app.state.proxy_show_detail;
        ui.checkbox(&mut detail, "详情").changed().then(|| {
            app.state.proxy_show_detail = detail;
        });
        ui.separator();
        ui.label("布局").on_hover_text("代理组列数");
        let mut cols = app.state.verge.proxy_layout_column as i32;
        let drag = egui::DragValue::new(&mut cols).range(1..=6);
        let drag_resp = ui.add(drag);
        if drag_resp.changed() && cols >= 1 {
            let cols = cols as u8;
            crate::ui::apply_verge(app, move |v| v.proxy_layout_column = cols);
        }
    });
    ui.add_space(8.0);

    let s = &app.state;
    let search = s.search_proxies.to_lowercase();
    let cols = s.verge.proxy_layout_column.max(1) as usize;

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("proxy-groups")
                .num_columns(cols)
                .spacing([8.0, 8.0])
                .show(ui, |ui| {
                    for gname in &s.group_order {
                        let Some(group) = s.proxies.get(gname.as_str()) else { continue };
                        ui.vertical(|ui| {
                            group_card(ui, s, group, gname, &search, &p, &mut acts);
                        });
                        ui.end_row();
                    }
                    if s.group_order.is_empty() {
                        ui.label(RichText::new("暂无代理组（等待内核 /proxies）").color(p.text_dim));
                    }
                });
        });

    for act in acts {
        match act {
            Act::SetMode(m) => crate::ui::apply_verge(app, move |v| v.clash_mode = m),
            Act::SelectProxy { group, node } => app.send(Cmd::SelectProxy { group, name: node }),
            Act::TestGroup(g) => app.send(Cmd::TestGroupDelay(Some(g))),
            Act::TestAll => app.send(Cmd::TestGroupDelay(None)),
        }
    }
}

fn group_card(
    ui: &mut egui::Ui,
    s: &State,
    group: &cv_core::clash_api::ProxyItem,
    gname: &str,
    search: &str,
    p: &Palette,
    acts: &mut Vec<Act>,
) {
    card(ui, p, |ui| {
        // 组头
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, egui::CornerRadius::same(6), type_label_color(&group.r#type, p));
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                &group.r#type[..1.min(group.r#type.len())],
                egui::FontId::proportional(11.0),
                Color32::WHITE,
            );
            ui.label(RichText::new(gname).strong().size(14.0));
            ui.label(
                RichText::new(type_label(&group.r#type))
                    .size(11.0)
                    .color(type_label_color(&group.r#type, p)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if s.testing_groups.contains(gname) {
                    ui.add(egui::Spinner::new());
                } else if ui.button("⚡").clicked() {
                    acts.push(Act::TestGroup(gname.to_string()));
                }
            });
        });
        // 当前节点
        if let Some(now) = &group.now {
            ui.label(
                RichText::new(now.clone())
                    .size(12.0)
                    .color(p.text_dim),
            );
        }
        ui.add_space(4.0);

        // 节点列表（延迟排序可选）
        let mut nodes: Vec<String> = group.all.clone();
        if s.proxy_sort_delay {
            nodes.sort_by_key(|n| {
                let d = s
                    .proxies
                    .get(n.as_str())
                    .and_then(|np| np.last_delay())
                    .unwrap_or(0);
                if d == 0 { u32::MAX } else { d }
            });
        }
        let selectable = group.selectable();
        for node in &nodes {
            if !search.is_empty() && !node.to_lowercase().contains(&search) {
                continue;
            }
            let Some(np) = s.proxies.get(node.as_str()) else { continue };
            let selected = group.now.as_deref() == Some(node.as_str());
            let dead = !np.alive.unwrap_or(true);
            let (rect, resp) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 26.0),
                egui::Sense::click(),
            );
            // 选中: 左竖条 + 底色
            if selected {
                ui.painter().rect_filled(rect, egui::CornerRadius::same(4), p.primary.linear_multiply(0.15));
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(rect.left() + 2.0, rect.top() + 4.0),
                        egui::pos2(rect.left() + 5.0, rect.bottom() - 4.0),
                    ),
                    egui::CornerRadius::same(2),
                    p.primary,
                );
            }
            let text_color = if dead { p.text_dim } else if selected { p.primary } else {
                if app_or_light(p) { Color32::BLACK } else { Color32::WHITE }
            };
            // 名字
            ui.painter().text(
                egui::pos2(rect.left() + 12.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                node,
                egui::FontId::proportional(12.0),
                text_color,
            );
            // 右侧: 延迟徽章
            let d = np.last_delay().unwrap_or(0);
            let badge = if d == 0 { "-".to_string() } else if d >= 100_000 { "超时".to_string() } else { format!("{d}ms") };
            ui.painter().text(
                egui::pos2(rect.right() - 8.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                badge,
                egui::FontId::proportional(11.0),
                delay_color(d, p),
            );
            // 详情模式: 协议类型
            if s.proxy_show_detail {
                ui.painter().text(
                    egui::pos2(rect.left() + 12.0, rect.bottom() - 4.0),
                    egui::Align2::LEFT_BOTTOM,
                    &np.r#type,
                    egui::FontId::proportional(9.0),
                    p.text_dim,
                );
            }
            if resp.clicked() && selectable && !selected {
                acts.push(Act::SelectProxy {
                    group: gname.to_string(),
                    node: node.clone(),
                });
            }
        }
    });
}

/// 浅色主题下节点文字用黑色（Palette 无 text 主色字段，从 bg 判断）
fn app_or_light(p: &Palette) -> bool {
    p.bg == Color32::from_rgb(0xF5, 0xF5, 0xF5)
}
