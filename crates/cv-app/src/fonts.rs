use egui::{FontData, FontDefinitions, FontFamily};

/// 安装系统中文字体（微软雅黑优先）
pub fn install(ctx: &egui::Context) {
    let candidates = [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyh.ttf",
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\simsun.ttc",
    ];
    for path in candidates {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let font = FontData::from_owned(bytes);
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert("cjk".into(), std::sync::Arc::new(font));
        // 追加到 proportional / monospace 末尾，作为 CJK 兜底
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("cjk".into());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("cjk".into());
        ctx.set_fonts(fonts);
        cv_core::log_info!("已加载中文字体: {path}");
        return;
    }
    cv_core::log_error!("未找到可用中文字体，界面中文可能显示异常");
}
