use egui::Color32;

pub struct IconImage {
    pub rgba: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 程序化绘制应用图标：深蓝渐变圆角方块 + 黄色闪电
pub fn render(size: usize, _accent: [u8; 3]) -> IconImage {
    let ss = 4; // 超采样
    let w = size * ss;
    let mut rgba = vec![0u8; size * size * 4];
    let radius = w as f32 * 0.22;

    // 闪电多边形（归一化 0..1）
    let bolt = [
        (0.58, 0.14),
        (0.26, 0.55),
        (0.46, 0.55),
        (0.38, 0.88),
        (0.74, 0.44),
        (0.52, 0.44),
        (0.64, 0.14),
    ];

    let point_in_poly = |px: f32, py: f32| -> bool {
        let mut inside = false;
        let n = bolt.len();
        let mut j = n - 1;
        for i in 0..n {
            let (xi, yi) = bolt[i];
            let (xj, yj) = bolt[j];
            let xi = xi * w as f32;
            let yi = yi * w as f32;
            let xj = xj * w as f32;
            let yj = yj * w as f32;
            if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
                inside = !inside;
            }
            j = i;
        }
        inside
    };

    for y in 0..size {
        for x in 0..size {
            let mut acc = [0u32; 4];
            for sy in 0..ss {
                for sx in 0..ss {
                    let px = (x * ss + sx) as f32 + 0.5;
                    let py = (y * ss + sy) as f32 + 0.5;
                    // 圆角矩形判定
                    let nx = px.max(radius).min(w as f32 - radius);
                    let ny = py.max(radius).min(w as f32 - radius);
                    let dist2 = (px - nx).powi(2) + (py - ny).powi(2);
                    let inside_bg = dist2 <= radius * radius;
                    let (r, g, b, a) = if inside_bg {
                        // 垂直渐变 深蓝→蓝
                        let t = py / w as f32;
                        let bg1 = [13.0, 27.0, 62.0];
                        let bg2 = [30.0, 60.0, 140.0];
                        let r = lerp(bg1[0], bg2[0], t);
                        let g = lerp(bg1[1], bg2[1], t);
                        let b = lerp(bg1[2], bg2[2], t);
                        // 内描边高光
                        let edge = radius * radius - dist2 < (radius * 0.12).powi(2);
                        if point_in_poly(px, py) {
                            // 闪电渐变 黄→浅黄
                            let t2 = py / w as f32;
                            let c1 = [255.0, 214.0, 10.0];
                            let c2 = [255.0, 240.0, 120.0];
                            (lerp(c1[0], c2[0], t2), lerp(c1[1], c2[1], t2), lerp(c1[2], c2[2], t2), 255.0)
                        } else if edge {
                            (r + 25.0, g + 35.0, b + 45.0, 255.0)
                        } else {
                            (r, g, b, 255.0)
                        }
                    } else {
                        (0.0, 0.0, 0.0, 0.0)
                    };
                    acc[0] += r as u32;
                    acc[1] += g as u32;
                    acc[2] += b as u32;
                    acc[3] += a as u32;
                }
            }
            let n = (ss * ss) as u32;
            let i = (y * size + x) * 4;
            rgba[i] = (acc[0] / n) as u8;
            rgba[i + 1] = (acc[1] / n) as u8;
            rgba[i + 2] = (acc[2] / n) as u8;
            rgba[i + 3] = (acc[3] / n) as u8;
        }
    }
    // 顶部高光弧（简易：上 20% 行提亮）
    IconImage { rgba, width: size, height: size }
}

/// 窗口图标
pub fn app_icon_image() -> IconImage {
    render(64, [30, 100, 220])
}

/// 托盘图标：根据状态变色（蓝=默认 绿=系统代理 橙=TUN）
pub fn tray_image(enable_sysproxy: bool, enable_tun: bool) -> tray_icon::Icon {
    let accent = if enable_tun {
        [240, 150, 30]
    } else if enable_sysproxy {
        [40, 170, 90]
    } else {
        [56, 120, 230]
    };
    let img = render(32, accent);
    tray_icon::Icon::from_rgba(img.rgba, img.width as u32, img.height as u32)
        .expect("构建托盘图标失败")
}

#[allow(dead_code)]
pub fn accent_color() -> Color32 {
    Color32::from_rgb(56, 120, 230)
}
