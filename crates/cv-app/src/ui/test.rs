use crate::app::App;
use crate::state::SiteStatus;
use crate::worker::Cmd;
use egui::RichText;

pub fn show(ui: &mut egui::Ui, app: &mut App) {
    let p = crate::ui::palette(app.state.dark_mode());

    ui.horizontal(|ui| {
        ui.label(RichText::new("测试").size(20.0).strong());
        ui.label(
            RichText::new("网络连通性测试（经当前代理出口）")
                .size(12.0)
                .color(p.text_dim),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if app.state.site_testing {
                ui.add(egui::Spinner::new());
            } else if ui.button("开始测试").clicked() {
                app.state.site_testing = true;
                let items = app.state.site_tests.clone();
                for (name, url, _) in items {
                    app.send(Cmd::TestSite { name, url });
                }
            }
        });
    });
    ui.add_space(6.0);

    egui::Grid::new("site_tests")
        .num_columns(3)
        .spacing([10.0, 10.0])
        .show(ui, |ui| {
            for (name, _url, status) in app.state.site_tests.iter() {
                crate::ui::card(ui, &p, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(name).size(14.0).strong());
                            match status {
                                SiteStatus::Pending => {
                                    ui.label(
                                        RichText::new("测试中…").size(12.0).color(p.text_dim),
                                    );
                                }
                                SiteStatus::Ok(ms) => {
                                    ui.label(
                                        RichText::new(format!("可达 · {ms} ms"))
                                            .size(12.0)
                                            .color(p.success),
                                    );
                                }
                                SiteStatus::Fail(err) => {
                                    let brief = if err.len() > 48 {
                                        format!("{}…", &err[..48])
                                    } else {
                                        err.clone()
                                    };
                                    ui.label(
                                        RichText::new(format!("不可达 · {brief}"))
                                            .size(12.0)
                                            .color(p.error),
                                    );
                                }
                            }
                        });
                    });
                });
                ui.end_row();
            }
        });
}
