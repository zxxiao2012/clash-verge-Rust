use crate::app::App;
use crate::state::ConnSort;
use crate::ui::{card, palette};
use crate::worker::Cmd;
use chrono::{DateTime, Local};
use cv_core::util::fmt_bytes;
use egui::RichText;

enum Act {
    CloseConnection(String),
    CloseAll,
}

pub fn show(ui: &mut egui::Ui, app: &mut App) {
    let p = palette(app.state.dark_mode());
    let mut acts: Vec<Act> = Vec::new();

    // 页头：统计 + 搜索 + 过滤 + 排序
    ui.horizontal(|ui| {
        ui.label(RichText::new("连接").size(20.0).strong());
        if let Some(conns) = &app.state.conns {
            let up = fmt_bytes(conns.upload_total);
            let down = fmt_bytes(conns.download_total);
            ui.label(
                RichText::new(format!("↑ {up}  ↓ {down}  ·  {} 条活跃", conns.connections.len()))
                    .size(12.0)
                    .color(p.text_dim),
            );
        }
    });
    ui.add_space(6.0);

    card(ui, &p, |ui| {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.state.search_conns)
                    .hint_text("搜索主机 / 进程 / 链路 / 规则")
                    .desired_width(220.0),
            );
            // 网络过滤
            let nets = ["all", "tcp", "udp"];
            egui::ComboBox::from_id_salt("conn-net")
                .selected_text(app.state.conn_network.clone())
                .width(70.0)
                .show_ui(ui, |ui| {
                    for n in nets {
                        ui.selectable_value(&mut app.state.conn_network, n.to_string(), n);
                    }
                });
            // 排序
            let sorts = [("默认", ConnSort::Default), ("↑上传速度", ConnSort::UpSpeed), ("↓下载速度", ConnSort::DownSpeed)];
            let label = match app.state.conn_sort {
                ConnSort::Default => "默认",
                ConnSort::UpSpeed => "↑上传速度",
                ConnSort::DownSpeed => "↓下载速度",
            };
            egui::ComboBox::from_id_salt("conn-sort")
                .selected_text(label)
                .width(110.0)
                .show_ui(ui, |ui| {
                    for (name, s) in sorts {
                        let is_sel = std::mem::discriminant(&app.state.conn_sort) == std::mem::discriminant(&s);
                        if ui.selectable_label(is_sel, name).clicked() {
                            app.state.conn_sort = s;
                        }
                    }
                });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.button("断开全部")
                    .on_hover_text("关闭所有连接")
                    .clicked()
                    .then(|| acts.push(Act::CloseAll));
            });
        });
    });
    ui.add_space(4.0);

    // 过滤 + 排序
    let s = &app.state;
    let mut open_detail: Option<String> = None;
    let Some(conns) = &s.conns else {
        ui.label(RichText::new("等待内核连接数据…").color(p.text_dim));
        return;
    };
    let q = s.search_conns.to_lowercase();
    let mut rows: Vec<&cv_core::clash_api::ConnItem> = conns
        .connections
        .iter()
        .filter(|c| {
            s.conn_network == "all"
                || c.metadata.network.eq_ignore_ascii_case(s.conn_network.as_str())
        })
        .filter(|c| {
            q.is_empty()
                || c.metadata.host.to_lowercase().contains(&q)
                || c.metadata.destination_ip.to_lowercase().contains(&q)
                || c.metadata.process.to_lowercase().contains(&q)
                || c.chains.iter().any(|l| l.to_lowercase().contains(&q))
                || c.rule.to_lowercase().contains(&q)
        })
        .collect();
    match s.conn_sort {
        ConnSort::Default => rows.sort_by(|a, b| b.start.cmp(&a.start)),
        ConnSort::UpSpeed => rows.sort_by(|a, b| {
            let sa = s.conn_speeds.get(&a.id).map(|v| v.0).unwrap_or(0.0);
            let sb = s.conn_speeds.get(&b.id).map(|v| v.0).unwrap_or(0.0);
            sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
        }),
        ConnSort::DownSpeed => rows.sort_by(|a, b| {
            let sa = s.conn_speeds.get(&a.id).map(|v| v.1).unwrap_or(0.0);
            let sb = s.conn_speeds.get(&b.id).map(|v| v.1).unwrap_or(0.0);
            sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
        }),
    }

    use egui_extras::{Column, TableBuilder};
    TableBuilder::new(ui)
        .striped(true)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::exact(58.0))
        .column(Column::initial(160.0).resizable(true))
        .column(Column::exact(74.0))
        .column(Column::exact(74.0))
        .column(Column::initial(150.0).resizable(true))
        .column(Column::initial(110.0).resizable(true))
        .column(Column::initial(90.0).resizable(true))
        .column(Column::exact(46.0))
        .column(Column::exact(22.0))
        .header(22.0, |mut h| {
            for t in ["时间", "主机", "↓速度", "↑速度", "链路", "规则", "进程", "网络", ""] {
                h.col(|ui| {
                    ui.label(RichText::new(t).size(11.0).color(p.text_dim));
                });
            }
        })
        .body(|mut body| {
            for c in rows {
                let id = c.id.clone();
                let speeds = s.conn_speeds.get(&c.id).copied();
                body.row(20.0, |mut row| {
                    row.col(|ui| {
                        let t = DateTime::parse_from_rfc3339(&c.start)
                            .map(|t| t.with_timezone(&Local).format("%H:%M:%S").to_string())
                            .unwrap_or_else(|_| c.start.chars().take(8).collect());
                        ui.label(RichText::new(t).size(11.0).color(p.text_dim));
                    });
                    row.col(|ui| {
                        let host = if c.metadata.host.is_empty() {
                            format!("{}:{}", c.metadata.destination_ip, c.metadata.destination_port)
                        } else {
                            c.metadata.host.clone()
                        };
                        if ui
                            .add(
                                egui::Label::new(RichText::new(host).size(12.0))
                                    .selectable(false)
                                    .truncate(),
                            )
                            .clicked()
                        {
                            open_detail = Some(id.clone());
                        }
                    });
                    row.col(|ui| {
                        let txt = speeds
                            .map(|v| format!("{}/s", fmt_bytes(v.1)))
                            .unwrap_or_else(|| "0 B/s".into());
                        ui.label(RichText::new(txt).size(11.0).color(p.success));
                    });
                    row.col(|ui| {
                        let txt = speeds
                            .map(|v| format!("{}/s", fmt_bytes(v.0)))
                            .unwrap_or_else(|| "0 B/s".into());
                        ui.label(RichText::new(txt).size(11.0).color(p.primary));
                    });
                    row.col(|ui| {
                        let chain = c.chains.iter().rev().cloned().collect::<Vec<_>>().join(" → ");
                        ui.add(egui::Label::new(RichText::new(chain).size(11.0)).truncate());
                    });
                    row.col(|ui| {
                        let rule = if c.rule_payload.is_empty() {
                            c.rule.clone()
                        } else {
                            format!("{}({})", c.rule, c.rule_payload)
                        };
                        ui.add(
                            egui::Label::new(RichText::new(rule).size(11.0).color(p.text_dim))
                                .truncate(),
                        );
                    });
                    row.col(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(c.metadata.process.clone()).size(11.0))
                                .truncate(),
                        );
                    });
                    row.col(|ui| {
                        let net = c.metadata.network.to_uppercase();
                        let color = if c.metadata.network.eq_ignore_ascii_case("tcp") {
                            p.primary
                        } else {
                            p.success
                        };
                        ui.label(RichText::new(net).size(10.0).color(color));
                    });
                    row.col(|ui| {
                        if ui.button("✕").on_hover_text("关闭此连接").clicked() {
                            acts.push(Act::CloseConnection(id.clone()));
                        }
                    });
                });
            }
        });

    // 详情对话框
    if let Some(id) = open_detail {
        app.state.conn_detail = Some(id);
    }
    if let Some(want) = app.state.conn_detail.clone() {
        let mut open = true;
        let mut close = false;
        let found = app
            .state
            .conns
            .as_ref()
            .and_then(|c| c.connections.iter().find(|c| c.id == want))
            .cloned();
        egui::Window::new("连接详情")
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .resizable(false)
            .show(ui.ctx(), |ui| {
                if let Some(c) = &found {
                    egui::Grid::new("conn-detail").num_columns(2).min_col_width(90.0).show(ui, |ui| {
                        let mut row = |k: &str, v: &str| {
                            ui.label(RichText::new(k).size(12.0).color(p.text_dim));
                            ui.label(RichText::new(v).size(12.0));
                            ui.end_row();
                        };
                        row("ID", &c.id);
                        row("主机", &c.metadata.host);
                        row("目标", &format!("{}:{}", c.metadata.destination_ip, c.metadata.destination_port));
                        row("源", &format!("{}:{}", c.metadata.source_ip, c.metadata.source_port));
                        row("网络", &c.metadata.network);
                        row("类型", &c.metadata.r#type);
                        row("进程", &c.metadata.process);
                        row("进程路径", &c.metadata.process_path);
                        row("规则", &format!("{} ({})", c.rule, c.rule_payload));
                        row("链路", &c.chains.iter().rev().cloned().collect::<Vec<_>>().join(" → "));
                        row("上传", &fmt_bytes(c.upload));
                        row("下载", &fmt_bytes(c.download));
                        row("开始时间", &c.start);
                    });
                    ui.add_space(6.0);
                    if ui.button("关闭此连接").clicked() {
                        close = true;
                    }
                } else {
                    ui.label("连接已关闭");
                }
            });
        if !open || close {
            if close {
                acts.push(Act::CloseConnection(want.clone()));
            }
            app.state.conn_detail = None;
        }
    }

    for act in acts {
        match act {
            Act::CloseConnection(id) => app.send(Cmd::CloseConnection(id)),
            Act::CloseAll => app.send(Cmd::CloseAllConnections),
        }
    }
}
