use crate::app::App;
use crate::state::LogSource;
use crate::ui::palette;
use egui::RichText;

pub fn show(ui: &mut egui::Ui, app: &mut App) {
    let p = palette(app.state.dark_mode());
    ui.horizontal(|ui| {
        ui.label(RichText::new("日志").size(20.0).strong());
        let paused = app.state.log_paused;
        if ui
            .button(if paused { "▶ 继续" } else { "⏸ 暂停" })
            .on_hover_text("暂停接收新日志")
            .clicked()
        {
            app.state.log_paused = !paused;
        }
        let desc = app.state.log_desc;
        if ui.button(if desc { "↓ 降序" } else { "↑ 升序" }).clicked() {
            app.state.log_desc = !desc;
        }
        let levels = ["all", "debug", "info", "warning", "error"];
        egui::ComboBox::from_id_salt("log-filter")
            .selected_text(format!("级别: {}", app.state.log_filter))
            .width(110.0)
            .show_ui(ui, |ui| {
                for l in levels {
                    let cur = app.state.log_filter.clone();
                    if ui
                        .selectable_label(cur == l, if l == "all" { "全部" } else { l })
                        .clicked()
                    {
                        app.state.log_filter = l.to_string();
                    }
                }
            });
        ui.add(
            egui::TextEdit::singleline(&mut app.state.search_logs)
                .hint_text("搜索")
                .desired_width(140.0),
        );
        let auto = app.state.auto_scroll;
        if ui
            .selectable_label(auto, if auto { "自动滚动 ✓" } else { "自动滚动" })
            .clicked()
        {
            app.state.auto_scroll = !auto;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("清空").clicked() {
                app.state.logs.clear();
            }
        });
    });
    ui.add_space(6.0);

    let filter = app.state.log_filter.clone();
    let q = app.state.search_logs.to_lowercase();
    let mut logs: Vec<&crate::state::LogLine> = app
        .state
        .logs
        .iter()
        .filter(|l| {
            filter == "all"
                || l.level == filter
                || (filter == "warning" && l.level == "warn")
        })
        .filter(|l| q.is_empty() || l.text.to_lowercase().contains(&q))
        .collect();
    if !app.state.log_desc {
        logs.reverse();
    }

    let row_height = 17.0;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .stick_to_bottom(app.state.auto_scroll && app.state.log_desc)
        .show_rows(ui, row_height, logs.len(), |ui, range| {
            for line in logs[range].iter() {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&line.ts)
                            .monospace()
                            .size(11.0)
                            .color(p.text_dim),
                    );
                    let src_tag = match line.src {
                        LogSource::Core => "[内核]",
                        LogSource::Clash => "[mihomo]",
                    };
                    ui.label(
                        RichText::new(src_tag)
                            .monospace()
                            .size(11.0)
                            .color(if line.src == LogSource::Core {
                                p.primary
                            } else {
                                p.success
                            }),
                    );
                    let level_color = match line.level.as_str() {
                        "error" => p.error,
                        "warn" | "warning" => p.warning,
                        "info" => p.success,
                        _ => p.text_dim,
                    };
                    ui.label(
                        RichText::new(format!("{:<7}", line.level))
                            .monospace()
                            .size(11.0)
                            .color(level_color),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(&line.text).monospace().size(11.0),
                        )
                        .truncate(),
                    );
                });
            }
        });
}
