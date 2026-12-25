use crate::app::App;
use crate::ui::{apply_verge, card, card_header, palette, Palette};
use crate::worker::Cmd;
use egui::RichText;

const DNS_TEMPLATE: &str = r#"# DNS 覆盖配置（enable: true 时合并进运行时配置）
enable: true
listen: 0.0.0.0:1053
enhanced-mode: fake-ip
fake-ip-range: 198.18.0.1/16
fake-ip-filter:
  - "*.lan"
  - "localhost.ptlogin2.qq.com"
default-nameserver:
  - https://223.5.5.5/dns-query
  - https://doh.pub/dns-query
nameserver:
  - https://doh.pub/dns-query
  - https://dns.alidns.com/dns-query
"#;

pub fn show(ui: &mut egui::Ui, app: &mut App) {
    let p = palette(app.state.dark_mode());
    let mut open_dns_editor = false;

    ui.horizontal(|ui| {
        ui.label(RichText::new("设置").size(20.0).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.state.search_settings)
                    .hint_text("搜索设置项")
                    .desired_width(160.0),
            );
        });
    });
    ui.add_space(8.0);

    let q = app.state.search_settings.to_lowercase();
    let visible = move |keywords: &str| q.is_empty() || keywords.contains(&q);

    // 预读全部状态（避免借用冲突）
    let v = app.state.verge.clone();
    let core_path = cv_core::dirs::locate_core(app.state.verge.core_path.as_deref());

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.columns(2, |cols| {
                show_left(&mut cols[0], app, &p, &v, &visible, &mut open_dns_editor);
                show_right(&mut cols[1], app, &p, &v, &core_path, &visible);
            });
        });

    if open_dns_editor {
        app.state.dns_text = std::fs::read_to_string(cv_core::dirs::dns_config_yaml())
            .unwrap_or_else(|_| DNS_TEMPLATE.to_string());
        app.state.dns_editor = true;
    }
    if app.state.dns_editor {
        show_dns_editor(ui.ctx(), app, &p);
    }
}

fn show_left(
    ui: &mut egui::Ui,
    app: &mut App,
    p: &Palette,
    v: &cv_core::model::Verge,
    visible: &dyn Fn(&str) -> bool,
    open_dns_editor: &mut bool,
) {
    // --- 系统设置 ---
    if visible("系统设置 tun 虚拟网卡 系统代理 自启 静默 托盘 代理守护 bypass") {
        card(ui, p, |ui| {
            card_header(ui, "🛡", "系统设置", p.primary, |_| {});
            ui.add_space(6.0);
            let tun = v.enable_tun_mode;
            row(ui, p, "Tun 模式", "通过虚拟网卡接管系统流量（需要管理员权限）", |ui| {
                if switch(ui, tun, p).clicked() {
                    apply_verge(app, |s| s.enable_tun_mode = !tun);
                }
            });
            let stack = v.tun_stack.clone();
            row(ui, p, "Tun 栈", "mixed / gvisor / system", |ui| {
                egui::ComboBox::from_id_salt("tun-stack")
                    .selected_text(stack.clone())
                    .width(90.0)
                    .show_ui(ui, |ui| {
                        for st in ["mixed", "gvisor", "system"] {
                            if ui.selectable_label(stack == st, st).clicked() {
                                let st = st.to_string();
                                apply_verge(app, move |s| s.tun_stack = st);
                            }
                        }
                    });
            });
            let sp = v.enable_system_proxy;
            row(ui, p, "系统代理", "设置系统代理指向内核", |ui| {
                if switch(ui, sp, p).clicked() {
                    apply_verge(app, |s| s.enable_system_proxy = !sp);
                }
            });
            let pac = v.enable_pac;
            row(ui, p, "PAC 模式", "系统代理改用 pac.js 自动配置（优先于系统代理开关）", |ui| {
                if switch(ui, pac, p).clicked() {
                    apply_verge(app, |s| s.enable_pac = !pac);
                }
            });
            let use_def = v.use_default_bypass;
            let bypass = v.system_proxy_bypass.clone();
            row(ui, p, "代理绕过", "不走系统代理的地址列表", |ui| {
                ui.horizontal(|ui| {
                    if ui.selectable_label(use_def, "默认列表").clicked() {
                        apply_verge(app, |s| s.use_default_bypass = !use_def);
                    }
                    if !use_def {
                        let mut b = bypass.clone();
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut b).desired_width(190.0),
                        );
                        if resp.lost_focus() {
                            apply_verge(app, move |s| s.system_proxy_bypass = b);
                        }
                    }
                });
            });
            let guard = v.enable_proxy_guard;
            row(ui, p, "代理守护", "定期检查并修复系统代理", |ui| {
                if switch(ui, guard, p).clicked() {
                    apply_verge(app, |s| s.enable_proxy_guard = !guard);
                }
            });
            if guard {
                let dur = v.proxy_guard_duration;
                row(ui, p, "守护间隔", "秒", |ui| {
                    let mut d = dur as i32;
                    ui.add(egui::DragValue::new(&mut d).range(1..=3600));
                    if d as u64 != dur {
                        let nd = d as u64;
                        apply_verge(app, move |s| s.proxy_guard_duration = nd);
                    }
                });
            }
            let al = v.enable_auto_launch;
            row(ui, p, "开机自启", "登录时自动启动", |ui| {
                if switch(ui, al, p).clicked() {
                    apply_verge(app, |s| s.enable_auto_launch = !al);
                }
            });
            let silent = v.enable_silent_start;
            row(ui, p, "静默启动", "启动时不显示窗口", |ui| {
                if switch(ui, silent, p).clicked() {
                    apply_verge(app, |s| s.enable_silent_start = !silent);
                }
            });
            let ct = v.close_to_tray;
            row(ui, p, "关闭到托盘", "关闭窗口时最小化到托盘", |ui| {
                if switch(ui, ct, p).clicked() {
                    apply_verge(app, |s| s.close_to_tray = !ct);
                }
            });
            let lite = v.enable_lite_mode;
            row(ui, p, "轻量模式", "启动隐藏窗口并暂停流量/连接/规则轮询", |ui| {
                if switch(ui, lite, p).clicked() {
                    apply_verge(app, |s| s.enable_lite_mode = !lite);
                }
            });
            #[cfg(target_os = "windows")]
            row(ui, p, "UWP 回环解除", "允许 UWP 应用访问本机代理端口（需管理员）", |ui| {
                if ui.button("解除").clicked() {
                    app.send(Cmd::UwpLoopback);
                }
            });
        });
        ui.add_space(6.0);
    }

    // --- Clash 设置 ---
    if visible("clash 设置 端口 混合 socks http 局域网 ipv6 dns 覆写 日志等级 统一延迟 外部控制") {
        let mut dns_clicked = false;
        card(ui, p, |ui| {
            card_header(ui, "⚙", "Clash 设置", p.success, |_| {});
            ui.add_space(6.0);
            let mixed = v.verge_mixed_port;
            row(ui, p, "混合端口", "HTTP + SOCKS 复用端口", |ui| {
                let mut val = mixed as i32;
                ui.add(egui::DragValue::new(&mut val).range(1024..=65535));
                if val as u16 != mixed {
                    let nv = val as u16;
                    apply_verge(app, move |s| s.verge_mixed_port = nv);
                }
            });
            let se = v.verge_socks_enabled;
            let sp = v.verge_socks_port;
            row(ui, p, "SOCKS 端口", "独立 SOCKS5 端口", |ui| {
                ui.horizontal(|ui| {
                    if switch(ui, se, p).clicked() {
                        apply_verge(app, |s| s.verge_socks_enabled = !se);
                    }
                    if se {
                        let mut val = sp as i32;
                        ui.add(egui::DragValue::new(&mut val).range(1024..=65535));
                        if val as u16 != sp {
                            let nv = val as u16;
                            apply_verge(app, move |s| s.verge_socks_port = nv);
                        }
                    }
                });
            });
            let he = v.verge_http_enabled;
            let hp = v.verge_port;
            row(ui, p, "HTTP 端口", "独立 HTTP 端口", |ui| {
                ui.horizontal(|ui| {
                    if switch(ui, he, p).clicked() {
                        apply_verge(app, |s| s.verge_http_enabled = !he);
                    }
                    if he {
                        let mut val = hp as i32;
                        ui.add(egui::DragValue::new(&mut val).range(1024..=65535));
                        if val as u16 != hp {
                            let nv = val as u16;
                            apply_verge(app, move |s| s.verge_port = nv);
                        }
                    }
                });
            });
            let lan = v.allow_lan;
            row(ui, p, "局域网连接", "允许局域网设备使用代理", |ui| {
                if switch(ui, lan, p).clicked() {
                    apply_verge(app, |s| s.allow_lan = !lan);
                }
            });
            let ipv6 = v.ipv6;
            row(ui, p, "IPv6", "开启 IPv6 支持", |ui| {
                if switch(ui, ipv6, p).clicked() {
                    apply_verge(app, |s| s.ipv6 = !ipv6);
                }
            });
            let ud = v.unified_delay;
            row(ui, p, "统一延迟", "去除握手延迟的统一延迟计算", |ui| {
                if switch(ui, ud, p).clicked() {
                    apply_verge(app, |s| s.unified_delay = !ud);
                }
            });
            let dns = v.enable_dns_settings;
            row(ui, p, "DNS 覆写", "使用自定义 DNS 配置", |ui| {
                ui.horizontal(|ui| {
                    if switch(ui, dns, p).clicked() {
                        apply_verge(app, |s| s.enable_dns_settings = !dns);
                    }
                    if ui.button("📝 编辑").clicked() {
                        dns_clicked = true;
                    }
                });
            });
            let ll = v.log_level.clone();
            row(ui, p, "日志等级", "内核日志级别", |ui| {
                egui::ComboBox::from_id_salt("log-level")
                    .selected_text(ll.clone())
                    .width(90.0)
                    .show_ui(ui, |ui| {
                        for l in ["debug", "info", "warning", "error"] {
                            if ui.selectable_label(ll == l, l).clicked() {
                                let l = l.to_string();
                                apply_verge(app, move |s| s.log_level = l);
                            }
                        }
                    });
            });
            let ec = v.enable_external_controller;
            row(ui, p, "外部控制", "允许局域网访问外部控制器 (0.0.0.0)", |ui| {
                if switch(ui, ec, p).clicked() {
                    apply_verge(app, |s| s.enable_external_controller = !ec);
                }
            });
        });
        if dns_clicked {
            *open_dns_editor = true;
        }
        ui.add_space(6.0);
    }
}

fn show_right(
    ui: &mut egui::Ui,
    app: &mut App,
    p: &Palette,
    v: &cv_core::model::Verge,
    core_path: &Option<std::path::PathBuf>,
    visible: &dyn Fn(&str) -> bool,
) {
    // --- Verge 基础 ---
    if visible("verge 基础 主题 布局 列数 延迟测试 超时 自动关闭 连接 内置增强") {
        card(ui, p, |ui| {
            card_header(ui, "🎨", "Verge 基础设置", p.warning, |_| {});
            ui.add_space(6.0);
            let theme = v.theme_mode.clone();
            row(ui, p, "主题模式", "浅色 / 深色", |ui| {
                egui::ComboBox::from_id_salt("theme")
                    .selected_text(if theme == "light" { "浅色" } else { "深色" })
                    .width(80.0)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(theme == "dark", "深色").clicked() {
                            apply_verge(app, |s| s.theme_mode = "dark".into());
                        }
                        if ui.selectable_label(theme == "light", "浅色").clicked() {
                            apply_verge(app, |s| s.theme_mode = "light".into());
                        }
                    });
            });
            let cols_n = v.proxy_layout_column;
            row(ui, p, "代理组列数", "代理页每行列数", |ui| {
                let mut val = cols_n as i32;
                ui.add(egui::DragValue::new(&mut val).range(1..=6));
                if val as u8 != cols_n {
                    let nv = val as u8;
                    apply_verge(app, move |s| s.proxy_layout_column = nv);
                }
            });
            let url = v.default_latency_test.clone();
            row(ui, p, "延迟测试链接", "测速使用的 URL", |ui| {
                let mut u = url.clone();
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut u)
                        .desired_width(220.0)
                        .hint_text("https://www.gstatic.com/generate_204"),
                );
                if resp.lost_focus() && u != url {
                    apply_verge(app, move |s| s.default_latency_test = u);
                }
            });
            let tmo = v.default_latency_timeout;
            row(ui, p, "延迟测试超时", "毫秒", |ui| {
                let mut val = tmo as i32;
                ui.add(egui::DragValue::new(&mut val).range(500..=10_000).suffix(" ms"));
                if val as u32 != tmo {
                    let nv = val as u32;
                    apply_verge(app, move |s| s.default_latency_timeout = nv);
                }
            });
            let acc = v.auto_close_connection;
            row(ui, p, "自动关闭连接", "切换节点/模式后断开旧连接", |ui| {
                if switch(ui, acc, p).clicked() {
                    apply_verge(app, |s| s.auto_close_connection = !acc);
                }
            });
            let ben = v.enable_builtin_enhanced;
            row(ui, p, "内置增强", "内置的配置增强处理", |ui| {
                if switch(ui, ben, p).clicked() {
                    apply_verge(app, |s| s.enable_builtin_enhanced = !ben);
                }
            });
        });
        ui.add_space(6.0);
    }

    // --- 备份与同步 ---
    if visible("备份 恢复 webdav 云端 导出 导入") {
        card(ui, p, |ui| {
            card_header(ui, "☁", "备份与同步", p.secondary, |_| {});
            ui.add_space(6.0);
            row(ui, p, "本地备份", "导出全部配置与订阅为 zip", |ui| {
                if ui.button("导出").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("clash-verge-cust-backup.zip")
                        .save_file()
                    {
                        app.send(Cmd::BackupLocal { path });
                    }
                }
            });
            row(ui, p, "本地恢复", "从 zip 备份恢复（覆盖当前配置）", |ui| {
                if ui.button("导入").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("zip 备份", &["zip"])
                        .pick_file()
                    {
                        app.send(Cmd::RestoreLocal { path });
                    }
                }
            });
            let url = v.webdav_url.clone();
            row(ui, p, "WebDAV 地址", "如 https://dav.example.com/backup", |ui| {
                let mut u = url.clone();
                let resp = ui.add(egui::TextEdit::singleline(&mut u).desired_width(190.0));
                if resp.lost_focus() && u != url {
                    apply_verge(app, move |s| s.webdav_url = u);
                }
            });
            let wu = v.webdav_username.clone();
            row(ui, p, "WebDAV 账号", "Basic 认证用户名（可留空）", |ui| {
                let mut u = wu.clone();
                let resp = ui.add(egui::TextEdit::singleline(&mut u).desired_width(190.0));
                if resp.lost_focus() && u != wu {
                    apply_verge(app, move |s| s.webdav_username = u);
                }
            });
            let wp = v.webdav_password.clone();
            row(ui, p, "WebDAV 密码", "Basic 认证密码", |ui| {
                let mut u = wp.clone();
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut u).desired_width(190.0).password(true),
                );
                if resp.lost_focus() && u != wp {
                    apply_verge(app, move |s| s.webdav_password = u);
                }
            });
            row(ui, p, "云端操作", "备份文件名 clash-verge-cust-backup.zip", |ui| {
                if ui.button("测试连接").clicked() {
                    app.send(Cmd::WebdavTest);
                }
                if ui.button("备份到云端").clicked() {
                    app.send(Cmd::WebdavBackup);
                }
                if ui.button("从云端恢复").clicked() {
                    app.send(Cmd::WebdavRestore);
                }
            });
        });
        ui.add_space(6.0);
    }

    // --- 全局热键 ---
    if visible("热键 快捷键 系统代理 tun 窗口 显示") {
        card(ui, p, |ui| {
            card_header(ui, "⌨", "全局热键", p.primary, |_| {});
            ui.add_space(6.0);
            let mut save: Option<(u8, String)> = None; // (槽位, 文本)
            let mut clear: Option<u8> = None;
            let hotkey_row = |ui: &mut egui::Ui, p: &Palette, label: &str, hint: &str, val: &Option<String>, slot: u8, save: &mut Option<(u8, String)>, clear: &mut Option<u8>| {
                row(ui, p, label, hint, |ui| {
                    let mut buf = val.clone().unwrap_or_default();
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut buf)
                            .desired_width(130.0)
                            .hint_text("如 Ctrl+Shift+V"),
                    );
                    if resp.lost_focus() {
                        let t = buf.trim().to_string();
                        if t.is_empty() {
                            *clear = Some(slot);
                        } else {
                            *save = Some((slot, t));
                        }
                    }
                });
            };
            hotkey_row(ui, p, "系统代理热键", "切换系统代理（格式 Ctrl+Shift+V）", &v.hotkey_sysproxy, 0, &mut save, &mut clear);
            hotkey_row(ui, p, "TUN 热键", "切换 TUN 模式", &v.hotkey_tun, 1, &mut save, &mut clear);
            hotkey_row(ui, p, "显示窗口热键", "显示/聚焦主窗口", &v.hotkey_window, 2, &mut save, &mut clear);
            if let Some((slot, text)) = save {
                if text.parse::<global_hotkey::hotkey::HotKey>().is_ok() {
                    apply_verge(app, move |s| {
                        let f = match slot {
                            0 => &mut s.hotkey_sysproxy,
                            1 => &mut s.hotkey_tun,
                            _ => &mut s.hotkey_window,
                        };
                        *f = Some(text);
                    });
                } else {
                    app.state.toast(true, format!("热键 {text} 格式无效，示例: Ctrl+Shift+V"));
                }
            }
            if let Some(slot) = clear {
                apply_verge(app, move |s| {
                    let f = match slot {
                        0 => &mut s.hotkey_sysproxy,
                        1 => &mut s.hotkey_tun,
                        _ => &mut s.hotkey_window,
                    };
                    *f = None;
                });
            }
        });
        ui.add_space(6.0);
    }

    // --- Verge 高级 ---
    if visible("verge 高级 内核 复制 目录 重启 版本 关于") {
        card(ui, p, |ui| {
            card_header(ui, "🔧", "Verge 高级设置", p.error, |_| {});
            ui.add_space(6.0);
            let core_txt = core_path
                .as_ref()
                .map(|c| c.to_string_lossy().to_string())
                .unwrap_or_else(|| "未找到".into());
            row(ui, p, "内核路径", &core_txt, |ui| {
                let _ = ui.label("");
            });
            row(ui, p, "内核管理", "从已安装的 Clash Verge 复制 mihomo 内核与 Geo 资源", |ui| {
                if ui.button("复制内核").clicked() {
                    app.send(Cmd::CopyKernelFromInstalled);
                }
            });
            row(ui, p, "从已安装版本导入", "导入已安装 Clash Verge 的订阅与全局配置", |ui| {
                if ui.button("导入").clicked() {
                    app.send(Cmd::ImportFromInstalled);
                }
            });
            row(ui, p, "数据目录", "配置与订阅文件所在位置", |ui| {
                if ui.button("打开").clicked() {
                    let _ = cv_core::util::open_in_explorer(&cv_core::dirs::app_dir());
                }
            });
            row(ui, p, "日志目录", "应用日志文件", |ui| {
                if ui.button("打开").clicked() {
                    let _ = cv_core::util::open_in_explorer(&cv_core::dirs::logs_dir());
                }
            });
            row(ui, p, "检查更新", "从 GitHub Releases 检查新版本", |ui| {
                if ui.button("检查").clicked() {
                    app.send(Cmd::CheckUpdate);
                }
            });
            #[cfg(windows)]
            {
                row(ui, p, "服务模式", "内核经系统服务以 SYSTEM 运行，TUN 无需应用提权", |ui| {
                    if ui.button("安装服务").clicked() {
                        app.send(Cmd::InstallService);
                    }
                    if ui.button("卸载服务").clicked() {
                        app.send(Cmd::UninstallService);
                    }
                });
                let sm = v.enable_service_mode;
                row(ui, p, "使用服务模式", "需先安装服务；开启后内核由服务托管", |ui| {
                    if crate::ui::switch(ui, sm, p).clicked() {
                        apply_verge(app, |s| s.enable_service_mode = !sm);
                    }
                });
            }
            row(ui, p, "重启内核", "重新启动 mihomo 进程", |ui| {
                if ui.button("重启").clicked() {
                    app.send(Cmd::RestartCore);
                }
            });
            row(ui, p, "重启应用", "退出并重新启动本程序", |ui| {
                if ui.button("重启").clicked() {
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = std::process::Command::new(exe).spawn();
                        app.state.quitting = true;
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            });
            ui.add_space(4.0);
            ui.separator();
            ui.label(
                RichText::new(format!("Clash Verge Rust {} · 纯 Rust 复刻版", env!("CARGO_PKG_VERSION")))
                    .size(11.0)
                    .color(p.text_dim),
            );
            ui.label(
                RichText::new("内核: verge-mihomo · 参考项目: clash-verge-rev")
                    .size(10.0)
                    .color(p.text_dim),
            );
        });
    }
}

fn show_dns_editor(ctx: &egui::Context, app: &mut App, p: &Palette) {
    let mut save = false;
    let mut close = false;
    egui::Window::new("DNS 覆写配置")
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .resizable(false)
        .default_size([540.0, 560.0])
        .show(ctx, |ui| {
            ui.label(
                RichText::new("YAML 格式，与基础模板深合并后写入运行时配置")
                    .size(11.0)
                    .color(p.text_dim),
            );
            ui.add_space(4.0);
            ui.add(
                egui::TextEdit::multiline(&mut app.state.dns_text)
                    .font(egui::TextStyle::Monospace)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(22),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("保存并应用").clicked() {
                    save = true;
                }
                if ui.button("关闭").clicked() {
                    close = true;
                }
                if ui.button("恢复模板").clicked() {
                    app.state.dns_text = DNS_TEMPLATE.to_string();
                }
            });
        });
    if save {
        let content = app.state.dns_text.clone();
        app.send(Cmd::SaveDnsConfig { content });
        app.state.dns_editor = false;
    }
    if close {
        app.state.dns_editor = false;
    }
}

fn row(
    ui: &mut egui::Ui,
    p: &Palette,
    name: &str,
    hint: &str,
    right: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(name).size(13.0));
            if !hint.is_empty() && hint.len() < 90 {
                ui.label(RichText::new(hint).size(11.0).color(p.text_dim));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            right(ui);
        });
    });
    ui.add_space(2.0);
}

use crate::ui::switch;
