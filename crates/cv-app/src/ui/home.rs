use crate::app::App;
use crate::state::State;
use crate::ui::{card, card_header, delay_color, fmt_speed, palette, setting_row, switch, Palette};
use crate::worker::Cmd;
use egui::{Color32, RichText};
use cv_core::util::{fmt_bytes, fmt_ts};

/// 帧内意图收集（规避 &state 与 &mut app 借用冲突）
enum Act {
    ToggleSysProxy,
    ToggleTun,
    SetMode(String),
    SelectProfile(String),
    RestartCore,
    TestAll,
    TestGroup(String),
    UpdateCurrent,
    ElevateRestart,
}

pub fn show(ui: &mut egui::Ui, app: &mut App) {
    let p = palette(app.state.dark_mode());
    let mut acts: Vec<Act> = Vec::new();

    // 顶部标题 + 快捷操作
    ui.horizontal(|ui| {
        ui.label(RichText::new("首页").size(20.0).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("🧪 测速全部").clicked() {
                acts.push(Act::TestAll);
            }
            if ui.button("🔁 重启内核").clicked() {
                acts.push(Act::RestartCore);
            }
            if ui.button("⏱ 更新订阅").clicked() {
                acts.push(Act::UpdateCurrent);
            }
            if ui.button("⚙ 卡片").clicked() {
                app.state.cards_dialog = true;
            }
        });
    });
    ui.add_space(8.0);

    // TUN 提权横幅
    if app.state.elevate_pending {
        egui::Frame::NONE
            .fill(p.warning.linear_multiply(0.2))
            .corner_radius(8)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("⚠ TUN 模式需要管理员权限");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("重启为管理员").clicked() {
                            acts.push(Act::ElevateRestart);
                        }
                    });
                });
            });
        ui.add_space(8.0);
    }

    let s = &app.state;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        // 第一行: 订阅 + 当前代理
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 8.0) / 2.0;
            ui.vertical(|ui| {
                ui.set_max_width(half);
                if s.card_enabled("profile") {
                    profile_card(ui, s, &p, &mut acts);
                }
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.set_max_width(half);
                if s.card_enabled("proxy") {
                    proxy_card(ui, s, &p, &mut acts);
                }
            });
        });

        // 第二行: 网络设置 + 出站模式
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 8.0) / 2.0;
            ui.vertical(|ui| {
                ui.set_max_width(half);
                if s.card_enabled("network") {
                    network_card(ui, s, &p, &mut acts);
                }
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.set_max_width(half);
                if s.card_enabled("mode") {
                    mode_card(ui, s, &p, &mut acts);
                }
            });
        });

        // 整行: 流量统计
        if s.card_enabled("traffic") {
            traffic_card(ui, s, &p);
        }
        // 内核信息
        if s.card_enabled("clashinfo") {
            clash_info_card(ui, s, &p);
        }
    });

    // 执行意图（借用已结束）
    for act in acts {
        match act {
            Act::ToggleSysProxy => {
                let on = !app.state.verge.enable_system_proxy;
                crate::ui::apply_verge(app, move |v| v.enable_system_proxy = on);
            }
            Act::ToggleTun => {
                let on = !app.state.verge.enable_tun_mode;
                crate::ui::apply_verge(app, move |v| v.enable_tun_mode = on);
            }
            Act::SetMode(m) => {
                crate::ui::apply_verge(app, move |v| v.clash_mode = m);
            }
            Act::SelectProfile(uid) => {
                app.send(Cmd::SelectProfile(uid));
            }
            Act::RestartCore => {
                app.send(Cmd::RestartCore);
            }
            Act::TestAll => {
                app.send(Cmd::TestGroupDelay(None));
            }
            Act::TestGroup(g) => {
                app.send(Cmd::TestGroupDelay(Some(g)));
            }
            Act::UpdateCurrent => {
                if let Some(uid) = app.state.profiles.current.clone() {
                    app.send(Cmd::UpdateProfile(uid));
                }
            }
            Act::ElevateRestart => {
                let _ = crate::elevate::restart_elevated(&["--enable-tun"]);
                app.state.quitting = true;
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    // 卡片开关对话框
    if app.state.cards_dialog {
        let mut open = true;
        let mut cards = app.state.verge.home_cards.clone();
        egui::Window::new("首页卡片管理")
            .open(&mut open)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                egui::Grid::new("cards").num_columns(2).show(ui, |ui| {
                    for (key, label) in crate::state::HOME_CARDS {
                        let mut on = cards.is_empty() || cards.iter().any(|c| c == key);
                        ui.checkbox(&mut on, label);
                        ui.end_row();
                        // 重建列表
                        if on {
                            if !cards.iter().any(|c| c == key) {
                                cards.push(key.to_string());
                            }
                        } else {
                            cards.retain(|c| c != key);
                        }
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("保存").clicked() {
                        app.state.cards_dialog = false;
                        crate::ui::apply_verge(app, move |v| v.home_cards = cards);
                    }
                    if ui.button("取消").clicked() {
                        app.state.cards_dialog = false;
                    }
                });
            });
        if !open {
            app.state.cards_dialog = false;
        }
    }
}

fn type_badge(ui: &mut egui::Ui, typ: &str, p: &Palette) {
    let color = match typ {
        "remote" => p.primary,
        "local" => p.success,
        "merge" => p.warning,
        "script" => Color32::from_rgb(0xBF, 0x5A, 0xF2),
        _ => p.text_dim,
    };
    let label = match typ {
        "remote" => "订阅",
        "local" => "本地",
        "merge" => "扩展",
        "script" => "脚本",
        t => t,
    };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 16.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, egui::CornerRadius::same(4), color);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(10.0),
        Color32::WHITE,
    );
}

fn profile_card(ui: &mut egui::Ui, s: &State, p: &Palette, acts: &mut Vec<Act>) {
    card(ui, p, |ui| {
        card_header(ui, "📄", "订阅", p.primary, |ui| {
            let profiles: Vec<(String, String)> = s
                .profiles
                .items
                .iter()
                .filter(|i| i.is_profile())
                .map(|i| (i.uid.clone(), i.name.clone().unwrap_or_else(|| i.uid.clone())))
                .collect();
            let cur = s.profiles.current.clone().unwrap_or_default();
            egui::ComboBox::from_id_salt("home-profile")
                .selected_text(
                    profiles
                        .iter()
                        .find(|(u, _)| *u == cur)
                        .map(|(_, n)| n.clone())
                        .unwrap_or_else(|| "无订阅".into()),
                )
                .width(160.0)
                .show_ui(ui, |ui| {
                    for (uid, name) in &profiles {
                        ui.selectable_label(uid.as_str() == cur, name).clicked().then(|| {
                            acts.push(Act::SelectProfile(uid.clone()));
                        });
                    }
                });
        });
        if let Some(item) = s.profiles.current_item() {
            ui.horizontal(|ui| {
                type_badge(ui, &item.typ, p);
                ui.label(RichText::new(item.name.clone().unwrap_or_else(|| item.uid.clone())).strong());
            });
            if let Some(d) = &item.desc {
                if !d.is_empty() {
                    ui.label(RichText::new(d).size(11.0).color(p.text_dim));
                }
            }
            let updated = item.updated.map(fmt_ts).unwrap_or_else(|| "从未".into());
            ui.label(RichText::new(format!("更新于 {updated}")).size(11.0).color(p.text_dim));
            // 用量条 + 到期
            if let Some(extra) = &item.extra {
                if extra.total > 0 {
                    let used = extra.upload + extra.download;
                    let total = extra.total;
                    let ratio = (used as f32 / total as f32).min(1.0);
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width() - 60.0, 6.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, egui::CornerRadius::same(3), p.node);
                    let color = if ratio > 0.9 { p.error } else if ratio > 0.7 { p.warning } else { p.primary };
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * ratio, rect.height())),
                        egui::CornerRadius::same(3),
                        color,
                    );
                    ui.label(
                        RichText::new(format!("{} / {}", fmt_bytes(used as f64), fmt_bytes(total as f64)))
                            .size(11.0)
                            .color(p.text_dim),
                    );
                }
                if extra.expire > 0 {
                    let days = (extra.expire - cv_core::util::now_ts()) / 86400;
                    let color = if days < 0 { p.error } else if days < 7 { p.warning } else { p.text_dim };
                    ui.label(RichText::new(if days < 0 { "已过期".into() } else { format!("{days} 天后到期") }).size(11.0).color(color));
                }
            }
        } else {
            ui.label(RichText::new("尚未选择订阅").color(p.text_dim));
        }
    });
}

fn proxy_card(ui: &mut egui::Ui, s: &State, p: &Palette, acts: &mut Vec<Act>) {
    card(ui, p, |ui| {
        card_header(ui, "🛡", "当前代理", p.success, |_| {
            // 当前组测速按钮放头部右侧（组名由下方选择）
        });
        // 组选择行
        let groups: Vec<&String> = s.group_order.iter().collect();
        let sel_group = groups
            .iter()
            .find(|g| s.proxies.get(g.as_str()).map(|pr| pr.selectable()).unwrap_or(false))
            .or(groups.first())
            .cloned();
        if let Some(g) = sel_group {
            let mut pick = g.clone();
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("home-group")
                    .selected_text(&pick)
                    .show_ui(ui, |ui| {
                        for grp in &groups {
                            ui.selectable_label(**grp == pick, grp.to_string())
                                .clicked()
                                .then(|| pick = (*grp).clone());
                        }
                    });
                if s.testing_groups.contains(&pick) {
                    ui.add(egui::Spinner::new());
                } else if ui.button("⚡").clicked() {
                    acts.push(Act::TestGroup(pick.clone()));
                }
            });
            if let Some(pr) = s.proxies.get(pick.as_str()) {
                let now = pr.now.clone().unwrap_or_default();
                ui.label(RichText::new(&now).strong());
                // 当前节点延迟
                if !pr.all.is_empty() {
                    let all = &pr.all;
                    if let Some(node) = s.proxies.get(now.as_str()) {
                        let d = node.last_delay().unwrap_or(0);
                        if d > 0 {
                            ui.label(
                                RichText::new(format!("{d} ms"))
                                    .size(12.0)
                                    .color(delay_color(d, p)),
                            );
                        }
                    }
                    ui.label(
                        RichText::new(format!("{} 个节点", all.len()))
                            .size(11.0)
                            .color(p.text_dim),
                    );
                }
            }
        } else {
            ui.label(RichText::new("暂无代理组").color(p.text_dim));
        }
    });
}

fn network_card(ui: &mut egui::Ui, s: &State, p: &Palette, acts: &mut Vec<Act>) {
    card(ui, p, |ui| {
        card_header(ui, "🌐", "网络设置", Color32::from_rgb(0x64, 0xD2, 0xFF), |_| {});
        setting_row(ui, "系统代理", &if s.verge.enable_system_proxy {
            format!("已开启 · 端口 {}", s.verge.verge_mixed_port)
        } else {
            "未开启".to_string()
        }, |ui| {
            if switch(ui, s.verge.enable_system_proxy, p).clicked() {
                acts.push(Act::ToggleSysProxy);
            }
        });
        setting_row(ui, "TUN 模式", &if s.verge.enable_tun_mode {
            format!("已开启 · {}", s.verge.tun_stack)
        } else {
            "未开启（虚拟网卡）".to_string()
        }, |ui| {
            if switch(ui, s.verge.enable_tun_mode, p).clicked() {
                acts.push(Act::ToggleTun);
            }
        });
    });
}

fn mode_card(ui: &mut egui::Ui, s: &State, p: &Palette, acts: &mut Vec<Act>) {
    card(ui, p, |ui| {
        card_header(ui, "🧭", "出站模式", Color32::from_rgb(0xBF, 0x5A, 0xF2), |_| {});
        let modes = [
            ("rule", "规则", "按规则分流"),
            ("global", "全局", "所有流量走代理"),
            ("direct", "直连", "所有流量直连"),
        ];
        for (key, name, desc) in modes {
            let selected = s.verge.clash_mode == key;
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::click());
            let fill = if selected { p.primary.linear_multiply(0.25) } else { Color32::TRANSPARENT };
            ui.painter().rect_filled(rect, egui::CornerRadius::same(6), fill);
            ui.painter().text(
                egui::pos2(rect.left() + 10.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                if selected { format!("● {name}") } else { format!("○ {name}") },
                egui::FontId::proportional(13.0),
                if selected { p.primary } else { p.text_dim },
            );
            ui.painter().text(
                egui::pos2(rect.right() - 10.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                desc,
                egui::FontId::proportional(11.0),
                p.text_dim,
            );
            if resp.clicked() && !selected {
                acts.push(Act::SetMode(key.to_string()));
            }
        }
    });
}

fn traffic_card(ui: &mut egui::Ui, s: &State, p: &Palette) {
    card(ui, p, |ui| {
        card_header(ui, "📈", "流量统计", p.secondary, |ui| {
            let conns = s.conns.as_ref().map(|c| c.connections.len()).unwrap_or(0);
            ui.label(RichText::new(format!("{} 活动连接", conns)).size(12.0).color(p.text_dim));
        });
        let (up, down) = s.cur_speed;
        let mem = s.conns.as_ref().map(|c| c.memory).unwrap_or(0.0);
        let totals = s
            .conns
            .as_ref()
            .map(|c| (c.upload_total, c.download_total))
            .unwrap_or((0.0, 0.0));
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 24.0) / 4.0;
            for (label, value, color) in [
                ("↑ 实时", fmt_speed(up), p.primary),
                ("↓ 实时", fmt_speed(down), p.success),
                ("累计 ↑", fmt_bytes(totals.0 as f64), p.text_dim),
                ("累计 ↓", fmt_bytes(totals.1 as f64), p.text_dim),
            ] {
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.label(RichText::new(label).size(11.0).color(p.text_dim));
                    ui.label(RichText::new(value).size(15.0).strong().color(color));
                });
                ui.add_space(8.0);
            }
        });
        ui.add_space(4.0);
        // 双曲线
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 60.0), egui::Sense::hover());
        let hist: Vec<(f64, f64)> = s.traffic_hist.iter().copied().collect();
        let max_v = hist.iter().map(|(u, d)| u.max(*d)).fold(1.0_f64, f64::max);
        let n = hist.len().max(2);
        let draw = |ui: &mut egui::Ui, pick: &dyn Fn(&(f64, f64)) -> f64, color| {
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
        draw(ui, &|x: &(f64, f64)| x.0, p.primary);
        draw(ui, &|x: &(f64, f64)| x.1, p.success);
        ui.label(
            RichText::new(format!("内存 {}", fmt_bytes(mem)))
                .size(11.0)
                .color(p.text_dim),
        );
    });
}

fn clash_info_card(ui: &mut egui::Ui, s: &State, p: &Palette) {
    card(ui, p, |ui| {
        card_header(ui, "⚙", "内核信息", p.text_dim, |ui| {
            let (txt, color) = match &s.core_status {
                crate::worker::CoreStatus::Running(pid) => (format!("运行中 · PID {pid}"), p.success),
                crate::worker::CoreStatus::Starting => ("启动中".into(), p.warning),
                crate::worker::CoreStatus::Stopped => ("已停止".into(), p.text_dim),
                crate::worker::CoreStatus::Failed(e) => (format!("失败: {e}"), p.error),
            };
            ui.label(RichText::new(txt).size(12.0).color(color));
        });
        egui::Grid::new("clash-info").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.label(RichText::new("内核版本").size(12.0).color(p.text_dim));
            ui.label(RichText::new(if s.core_version.is_empty() { "-".into() } else { format!("mihomo {}", s.core_version) }).size(12.0));
            ui.end_row();
            ui.label(RichText::new("外部控制").size(12.0).color(p.text_dim));
            ui.label(RichText::new(s.verge.ec_addr()).size(12.0).monospace());
            ui.end_row();
            ui.label(RichText::new("混合端口").size(12.0).color(p.text_dim));
            ui.label(RichText::new(s.verge.verge_mixed_port.to_string()).size(12.0).monospace());
            ui.end_row();
            ui.label(RichText::new("当前订阅").size(12.0).color(p.text_dim));
            let prof = s
                .profiles
                .current_item()
                .map(|i| i.name.clone().unwrap_or_else(|| i.uid.clone()))
                .unwrap_or_else(|| "-".into());
            ui.label(RichText::new(prof).size(12.0));
            ui.end_row();
            ui.label(RichText::new("规则数").size(12.0).color(p.text_dim));
            ui.label(RichText::new(s.rules.len().to_string()).size(12.0).monospace());
            ui.end_row();
        });
    });
}
