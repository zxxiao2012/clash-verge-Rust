use crate::app::App;
use crate::ui::{card, fmt_ago, palette, Palette};
use crate::worker::Cmd;
use cv_core::util::{fmt_bytes, now_ts};
use egui::{Color32, RichText};

enum Act {
    ImportUrl,
    ImportFile,
    CreateLocal,
    CreateMerge(Option<String>),
    CreateScript(Option<String>),
    CreateItem { kind: String, for_uid: Option<String> },
    SelectProfile(String),
    UpdateProfile(String),
    DeleteProfile(String),
    RenameProfile { uid: String, name: String },
    SetDesc { uid: String, desc: String },
    Reorder { uid: String, up: bool },
    OpenFile(String),
    Reactivate,
    UpdateAll,
    SetInterval { uid: String, minutes: i64 },
}

pub fn show(ui: &mut egui::Ui, app: &mut App) {
    let p = palette(app.state.dark_mode());
    let mut acts: Vec<Act> = Vec::new();

    // 页头
    ui.horizontal(|ui| {
        ui.label(RichText::new("订阅").size(20.0).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("🔁 重新激活").on_hover_text("重新生成运行时配置并重启内核").clicked() {
                acts.push(Act::Reactivate);
            }
            if ui.button("📋 运行时配置").on_hover_text("查看生成的 config.yaml").clicked() {
                app.state.runtime_text = serde_yaml::to_string(
                    &app.state.runtime.clone().unwrap_or(serde_yaml::Value::Null),
                )
                .unwrap_or_else(|_| "(无法序列化)".into());
                app.state.view_runtime = true;
            }
            if ui.button("🔄 更新全部").clicked() {
                acts.push(Act::UpdateAll);
            }
        });
    });
    ui.add_space(8.0);

    // 导入行
    card(ui, &p, |ui| {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.state.import_url)
                    .hint_text("订阅链接 https://…")
                    .desired_width(ui.available_width() * 0.45),
            );
            ui.add(
                egui::TextEdit::singleline(&mut app.state.import_name)
                    .hint_text("名称（可选）")
                    .desired_width(100.0),
            );
            let mut show_opts = app.state.show_import_opts;
            if ui.button(if show_opts { "▾ 选项" } else { "▸ 选项" }).clicked() {
                show_opts = !show_opts;
                app.state.show_import_opts = show_opts;
            }
            if ui.button("导入").clicked() {
                acts.push(Act::ImportUrl);
            }
        });
        if app.state.show_import_opts {
            ui.horizontal(|ui| {
                ui.label(RichText::new("描述").size(12.0).color(p.text_dim));
                ui.add(
                    egui::TextEdit::singleline(&mut app.state.import_desc)
                        .hint_text("订阅描述（可选）")
                        .desired_width(160.0),
                );
                ui.label(RichText::new("UA").size(12.0).color(p.text_dim));
                ui.add(
                    egui::TextEdit::singleline(&mut app.state.import_ua)
                        .hint_text("clash-verge/v2.6.0")
                        .desired_width(150.0),
                );
                ui.label(RichText::new("间隔(分)").size(12.0).color(p.text_dim));
                ui.add(egui::DragValue::new(&mut app.state.import_interval).range(0..=100_000));
            });
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("📁 本地文件").clicked() {
                acts.push(Act::ImportFile);
            }
            if ui.button("➕ 新建配置").clicked() {
                acts.push(Act::CreateLocal);
            }
            if ui.button("➕ 扩展配置").on_hover_text("全局 Merge 扩展").clicked() {
                acts.push(Act::CreateMerge(None));
            }
            if ui.button("➕ 全局脚本").on_hover_text("全局 Script（JavaScript）").clicked() {
                acts.push(Act::CreateScript(None));
            }
        });
    });
    ui.add_space(4.0);

    // 订阅卡片列表
    let s = &app.state;
    let current = s.profiles.current.clone().unwrap_or_default();
    let mut open_rename: Option<(bool, String, String)> = None; // (is_desc, uid, 初值)
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for item in &s.profiles.items {
                let uid = item.uid.clone();
                let name = item.name.clone().unwrap_or_else(|| uid.clone());
                let is_current = uid == current;
                let typ = item.typ.clone();
                let updated = item.updated.unwrap_or(-1);
                let extra = item.extra.clone();
                let url = item.url.clone();
                let home = item.home.clone();
                let desc = item.desc.clone().unwrap_or_default();
                let interval = item
                    .option
                    .as_ref()
                    .and_then(|o| o.update_interval)
                    .unwrap_or(0);
                let opt_uid = uid.clone();

                let resp = card(ui, &p, |ui| {
                    ui.horizontal(|ui| {
                        // 名称 + 徽章
                        type_badge(ui, &typ, &p);
                        ui.label(RichText::new(name.clone()).size(14.0).strong());
                        if is_current {
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(36.0, 16.0), egui::Sense::hover());
                            ui.painter().rect_filled(rect, egui::CornerRadius::same(4), p.primary);
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "当前",
                                egui::FontId::proportional(10.0),
                                Color32::WHITE,
                            );
                        }
                        if typ == "remote" && url.is_some() {
                            if ui.button("更新").clicked() {
                                acts.push(Act::UpdateProfile(uid.clone()));
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(if updated < 0 { "从未更新".into() } else { fmt_ago(now_ts() - updated) })
                                    .size(11.0)
                                    .color(p.text_dim),
                            );
                        });
                    });
                    if !desc.is_empty() {
                        ui.label(RichText::new(desc.clone()).size(11.0).color(p.text_dim));
                    }
                    // 用量 + 到期 + 间隔 + 主页
                    ui.horizontal(|ui| {
                        if let Some(ex) = &extra {
                            let total = ex.total;
                            if total > 0 {
                                let used = ex.upload + ex.download;
                                let ratio = (used as f32 / total as f32).min(1.0);
                                let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(120.0, 5.0), egui::Sense::hover());
                                ui.painter().rect_filled(bar_rect, egui::CornerRadius::same(2), p.node);
                                let color = if ratio > 0.9 { p.error } else if ratio > 0.7 { p.warning } else { p.primary };
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(bar_rect.min, egui::vec2(bar_rect.width() * ratio, bar_rect.height())),
                                    egui::CornerRadius::same(2),
                                    color,
                                );
                                ui.label(
                                    RichText::new(format!("{} / {}", fmt_bytes(used as f64), fmt_bytes(total as f64)))
                                        .size(11.0)
                                        .color(p.text_dim),
                                );
                            }
                            if ex.expire > 0 {
                                let days = (ex.expire - now_ts()) / 86400;
                                let color = if days < 0 { p.error } else if days < 7 { p.warning } else { p.text_dim };
                                ui.label(
                                    RichText::new(if days < 0 { "已过期".into() } else { format!("{days} 天后到期") })
                                        .size(11.0)
                                        .color(color),
                                );
                            }
                        }
                        if interval > 0 {
                            ui.label(
                                RichText::new(format!("每 {interval} 分钟更新"))
                                    .size(11.0)
                                    .color(p.text_dim),
                            );
                        }
                        if let Some(h) = &home {
                            if !h.is_empty() {
                                ui.hyperlink_to("主页", h).on_hover_text(h);
                            }
                        }
                    });
                });

                // 右键菜单
                resp.context_menu(|ui| {
                    if ui.button("启用").clicked() {
                        acts.push(Act::SelectProfile(uid.clone()));
                        ui.close_menu();
                    }
                    if typ == "remote" && ui.button("更新").clicked() {
                        acts.push(Act::UpdateProfile(uid.clone()));
                        ui.close_menu();
                    }
                    if ui.button("编辑文件").clicked() {
                        acts.push(Act::OpenFile(uid.clone()));
                        ui.close_menu();
                    }
                    if ui.button("编辑元数据").clicked() {
                        open_rename = Some((true, uid.clone(), desc.clone()));
                        ui.close_menu();
                    }
                    if ui.button("重命名").clicked() {
                        open_rename = Some((false, uid.clone(), name.clone()));
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("⬆ 上移").clicked() {
                        acts.push(Act::Reorder { uid: uid.clone(), up: true });
                        ui.close_menu();
                    }
                    if ui.button("⬇ 下移").clicked() {
                        acts.push(Act::Reorder { uid: uid.clone(), up: false });
                        ui.close_menu();
                    }
                    if item.is_profile() {
                        ui.separator();
                        if ui.button("新建伴生扩展配置").clicked() {
                            acts.push(Act::CreateMerge(Some(uid.clone())));
                            ui.close_menu();
                        }
                        if ui.button("新建伴生脚本").clicked() {
                            acts.push(Act::CreateScript(Some(uid.clone())));
                            ui.close_menu();
                        }
                        if ui.button("新建伴生规则").clicked() {
                            acts.push(Act::CreateItem { kind: "rules".into(), for_uid: Some(uid.clone()) });
                            ui.close_menu();
                        }
                        if ui.button("新建伴生节点").clicked() {
                            acts.push(Act::CreateItem { kind: "proxies".into(), for_uid: Some(uid.clone()) });
                            ui.close_menu();
                        }
                        if ui.button("新建伴生代理组").clicked() {
                            acts.push(Act::CreateItem { kind: "groups".into(), for_uid: Some(uid.clone()) });
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui.button("打开文件位置").clicked() {
                        acts.push(Act::OpenFile(uid.clone()));
                        ui.close_menu();
                    }
                    if item.typ == "remote" {
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label("更新间隔(分):");
                            let mut mins = interval;
                            let dv = egui::DragValue::new(&mut mins)
                                .range(0..=100_000)
                                .suffix(" 分");
                            if ui.add(dv).changed() {
                                acts.push(Act::SetInterval { uid: uid.clone(), minutes: mins });
                            }
                        });
                    }
                    ui.separator();
                    if ui.button("删除").clicked() {
                        acts.push(Act::DeleteProfile(uid.clone()));
                        ui.close_menu();
                    }
                });
                let _ = opt_uid;
            }
            if s.profiles.items.is_empty() {
                ui.label(RichText::new("尚无配置，导入订阅或从设置页\"从已安装版本导入\"").color(p.text_dim));
            }
        });

    // 应用重命名/编辑描述请求（延迟到 s 借用结束）
    if let Some((is_desc, uid, initial)) = open_rename {
        app.state.rename_for = format!("{}:{uid}", if is_desc { "desc" } else { "name" });
        app.state.rename_buf = initial;
    }

    // 重命名 / 编辑元数据 对话框
    if !app.state.rename_for.is_empty() {
        let for_what = app.state.rename_for.clone();
        egui::Window::new(if for_what.starts_with("desc:") { "编辑描述" } else { "重命名" })
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .resizable(false)
            .show(ui.ctx(), |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.state.rename_buf)
                        .desired_width(280.0),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("确定").clicked() {
                        let buf = app.state.rename_buf.clone();
                        if let Some(uid) = for_what.strip_prefix("desc:") {
                            acts.push(Act::SetDesc { uid: uid.to_string(), desc: buf });
                        } else if let Some(uid) = for_what.strip_prefix("name:") {
                            acts.push(Act::RenameProfile { uid: uid.to_string(), name: buf });
                        }
                        app.state.rename_for.clear();
                    }
                    if ui.button("取消").clicked() {
                        app.state.rename_for.clear();
                    }
                });
            });
    }

    // 运行时配置查看器
    if app.state.view_runtime {
        let mut open = true;
        let text = app.state.runtime_text.clone();
        egui::Window::new("运行时配置 (config.yaml)")
            .open(&mut open)
            .default_size([560.0, 620.0])
            .show(ui.ctx(), |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut text.as_str())
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY)
                            .interactive(false),
                    );
                });
            });
        if !open {
            app.state.view_runtime = false;
        }
    }

    // 执行意图
    for act in acts {
        match act {
            Act::ImportUrl => {
                let url = app.state.import_url.trim().to_string();
                if url.is_empty() {
                    app.state.toast(true, "请输入订阅链接");
                    continue;
                }
                let name = app.state.import_name.trim().to_string();
                let desc = app.state.import_desc.trim().to_string();
                let ua = app.state.import_ua.trim().to_string();
                let interval = if app.state.import_interval > 0 { Some(app.state.import_interval) } else { None };
                app.send(Cmd::ImportUrl {
                    name,
                    url,
                    desc: if desc.is_empty() { None } else { Some(desc) },
                    user_agent: if ua.is_empty() { None } else { Some(ua) },
                    interval,
                });
                app.state.import_url.clear();
                app.state.import_name.clear();
                app.state.import_desc.clear();
            }
            Act::ImportFile => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Clash 配置", &["yaml", "yml"])
                    .pick_file()
                {
                    let name = path
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default();
                    app.send(Cmd::ImportFile { path, name: Some(name) });
                }
            }
            Act::CreateLocal => {
                app.send(Cmd::CreateLocal { name: "本地配置".into() });
            }
            Act::CreateMerge(for_uid) => {
                app.send(Cmd::CreateItem {
                    kind: "merge".into(),
                    name: "扩展配置".into(),
                    for_uid,
                });
            }
            Act::CreateScript(for_uid) => {
                app.send(Cmd::CreateItem {
                    kind: "script".into(),
                    name: "脚本".into(),
                    for_uid,
                });
            }
            Act::CreateItem { kind, for_uid } => {
                let name = match kind.as_str() {
                    "rules" => "伴生规则",
                    "proxies" => "伴生节点",
                    "groups" => "伴生代理组",
                    _ => "扩展条目",
                };
                app.send(Cmd::CreateItem { kind, name: name.into(), for_uid });
            }
            Act::SelectProfile(uid) => app.send(Cmd::SelectProfile(uid)),
            Act::UpdateProfile(uid) => app.send(Cmd::UpdateProfile(uid)),
            Act::DeleteProfile(uid) => app.send(Cmd::DeleteProfile(uid)),
            Act::RenameProfile { uid, name } => app.send(Cmd::RenameProfile { uid, name }),
            Act::SetDesc { uid, desc } => app.send(Cmd::SetDesc { uid, desc }),
            Act::Reorder { uid, up } => app.send(Cmd::ReorderProfile { uid, up }),
            Act::OpenFile(uid) => {
                if let Some(path) = app.state.profiles.get(&uid).and_then(|i| i.file_path()) {
                    let _ = cv_core::util::open_in_explorer(&path);
                }
            }
            Act::Reactivate => app.send(Cmd::ReactivateProfile),
            Act::UpdateAll => app.send(Cmd::UpdateAllProfiles),
            Act::SetInterval { uid, minutes } => {
                app.send(Cmd::SetUpdateInterval { uid, minutes });
            }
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

/// 文件编辑器覆盖页（app.rs 在 editor_open 时全屏调用）
pub fn show_editor(ui: &mut egui::Ui, app: &mut App) {
    let p = palette(app.state.dark_mode());
    let Some(ed) = app.state.editor.clone() else { return };
    egui::TopBottomPanel::top("editor-top").show_inside(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("编辑").size(16.0).strong());
            ui.label(RichText::new(ed.name.clone()).size(13.0).color(p.text_dim));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("保存 (Ctrl+S)").clicked() {
                    app.save_editor();
                }
                if ui.button("返回 (Esc)").clicked() {
                    app.state.editor = None;
                }
            });
        });
    });
    let mut content = ed.content;
    let mut changed = false;
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(p.bg).inner_margin(egui::Margin::same(10)))
        .show_inside(ui, |ui| {
            let resp = ui.add(
                egui::TextEdit::multiline(&mut content)
                    .font(egui::TextStyle::Monospace)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(30),
            );
            changed = resp.changed();
            // Ctrl+S / Esc
            ui.input(|i| {
                if i.modifiers.command && i.key_pressed(egui::Key::S) {
                    app.save_editor();
                }
                if i.key_pressed(egui::Key::Escape) {
                    app.state.editor = None;
                }
            });
        });
    if changed {
        if let Some(e) = app.state.editor.as_mut() {
            e.content = content;
            e.dirty = true;
        }
    }
}
