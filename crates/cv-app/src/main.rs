#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod elevate;
mod fonts;
mod icon;
mod smoke;
mod state;
mod tray;
mod ui;
mod worker;

use std::sync::mpsc;

fn main() -> eframe::Result {
    // 命令行
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--smoke") {
        let code = smoke::run_smoke();
        std::process::exit(code);
    }
    let elevated = args.iter().any(|a| a == "--elevated");
    let auto_tun = args.iter().any(|a| a == "--enable-tun");

    // 单实例
    if !cv_core::singleton::acquire("clash-verge-cust", if elevated { 8000 } else { 0 }) {
        // 已有实例：聚焦已有窗口后退出
        tray::focus_existing();
        return Ok(());
    }

    cv_core::logger::init();

    let (cmd_tx, cmd_rx) = mpsc::channel::<worker::Cmd>();
    let (evt_tx, evt_rx) = mpsc::channel::<worker::Event>();
    let worker_handle = std::thread::Builder::new()
        .name("worker".into())
        .spawn(move || worker::run(cmd_rx, evt_tx))
        .expect("spawn worker thread");

    tray::init_handlers();

    let icon_image = icon::app_icon_image();
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([920.0, 620.0])
            .with_min_inner_size([760.0, 520.0])
            .with_icon(std::sync::Arc::new(eframe::egui::IconData {
                rgba: icon_image.rgba.clone(),
                width: icon_image.width as u32,
                height: icon_image.height as u32,
            }))
            .with_title("Clash Verge Cust"),
        ..Default::default()
    };

    let cmd_tx2 = cmd_tx.clone();
    let result = eframe::run_native(
        "Clash Verge Cust",
        native_options,
        Box::new(move |cc| {
            Ok(Box::new(app::App::new(cc, cmd_tx2.clone(), evt_rx, elevated, auto_tun)))
        }),
    );

    // 通知 worker 退出并等待
    let _ = cmd_tx.send(worker::Cmd::Quit);
    let _ = worker_handle.join();
    cv_core::log_info!("应用退出");
    result
}
