//! 生成应用图标资源：assets/icon.png (256) 与 assets/icon.ico (16/32/48/256)
//! 用法: cargo run -p cv-app --example gen-icon -- [输出目录，默认仓库根 assets/]
use std::env;
use std::fs;
use std::path::PathBuf;

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 与 src/icon.rs 保持一致的绘制逻辑（程序化：深蓝渐变圆角方块 + 黄色闪电）
fn render(size: usize) -> Vec<u8> {
    let ss = 4;
    let w = size * ss;
    let mut rgba = vec![0u8; size * size * 4];
    let radius = w as f32 * 0.22;
    let bolt = [
        (0.58f32, 0.14f32),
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
            let (xi, yi, xj, yj) = (xi * w as f32, yi * w as f32, xj * w as f32, yj * w as f32);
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
                    let nx = px.max(radius).min(w as f32 - radius);
                    let ny = py.max(radius).min(w as f32 - radius);
                    let dist2 = (px - nx).powi(2) + (py - ny).powi(2);
                    let inside_bg = dist2 <= radius * radius;
                    let (r, g, b, a) = if inside_bg {
                        let t = py / w as f32;
                        let bg1 = [13.0, 27.0, 62.0];
                        let bg2 = [30.0, 60.0, 140.0];
                        let r = lerp(bg1[0], bg2[0], t);
                        let g = lerp(bg1[1], bg2[1], t);
                        let b = lerp(bg1[2], bg2[2], t);
                        let edge = radius * radius - dist2 < (radius * 0.12).powi(2);
                        if point_in_poly(px, py) {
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
    rgba
}

fn encode_png(size: usize, rgba: &[u8], path: &PathBuf) {
    let file = fs::File::create(path).expect("create png");
    let w = std::io::BufWriter::new(file);
    let mut enc = png::Encoder::new(w, size as u32, size as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    writer.write_image_data(rgba).expect("png data");
}

/// 单帧 BMP（32bpp 自底向上 + AND 掩码），rc 兼容
fn bmp_frame(size: usize, rgba: &[u8]) -> Vec<u8> {
    let mut d = Vec::new();
    let and_row = ((size + 31) / 32) * 4;
    let and_size = and_row * size;
    let img_size = size * size * 4;
    // BITMAPINFOHEADER
    d.extend_from_slice(&40u32.to_le_bytes());
    d.extend_from_slice(&(size as i32).to_le_bytes());
    d.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // 高度×2（XOR+AND）
    d.extend_from_slice(&1u16.to_le_bytes());
    d.extend_from_slice(&32u16.to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes());
    d.extend_from_slice(&((img_size + and_size) as u32).to_le_bytes());
    d.extend_from_slice(&0i32.to_le_bytes());
    d.extend_from_slice(&0i32.to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes());
    // 像素（自底向上，BGRA）
    for y in (0..size).rev() {
        for x in 0..size {
            let i = (y * size + x) * 4;
            d.push(rgba[i + 2]);
            d.push(rgba[i + 1]);
            d.push(rgba[i]);
            d.push(rgba[i + 3]);
        }
    }
    // AND 掩码全 0（alpha 生效）
    d.extend(std::iter::repeat(0u8).take(and_size));
    d
}

/// ICO 容器：ICONDIR(6B) + 每帧 ICONDIRENTRY(16B) + BMP 帧数据
fn build_ico(frames: &[(usize, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]); // 保留字(2B=0), 类型(2B=1=ICO)
    out.extend_from_slice(&(frames.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * frames.len();
    for (size, data) in frames {
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        out.push(dim); // 宽
        out.push(dim); // 高
        out.push(0); // 调色板
        out.push(0); // 保留
        out.extend_from_slice(&1u16.to_le_bytes()); // 平面
        out.extend_from_slice(&32u16.to_le_bytes()); // bpp
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += data.len();
    }
    for (_, data) in frames {
        out.extend_from_slice(data);
    }
    out
}

fn main() {
    let out_dir = env::args().nth(1).unwrap_or_else(|| "../../assets".into());
    let dir = PathBuf::from(out_dir);
    fs::create_dir_all(&dir).expect("mkdir");
    let mut frames = Vec::new();
    for &size in &[256usize, 48, 32, 16] {
        let rgba = render(size);
        if size == 256 {
            encode_png(256, &rgba, &dir.join("icon.png"));
        }
        frames.push((size, bmp_frame(size, &rgba)));
    }
    fs::write(dir.join("icon.ico"), build_ico(&frames)).expect("write ico");
    println!("icons written to {}", dir.display());
}
