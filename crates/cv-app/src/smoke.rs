//! 无头端到端自检（真实订阅）：导入已安装版订阅 → 拉起内核 → 全组测速 → 切换节点 → TUN 配置生成校验。
//!
//! 用法: `clash-verge-cust.exe --smoke`
//! 前提: 先退出正在运行的 GUI 实例（单实例互斥 + 内核端口会冲突）。
//! 不改动系统代理（见 worker::apply_sysproxy_state 的安全清除逻辑）、不真正启用 TUN（需提权）。
use crate::worker::{self, Cmd, CoreStatus, Event};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn step(name: &str, ok: bool, detail: String) -> bool {
    println!("[{}] {} — {}", if ok { "PASS" } else { "FAIL" }, name, detail);
    ok
}

pub fn run_smoke() -> i32 {
    if !cv_core::singleton::acquire("clash-verge-cust", 0) {
        eprintln!("[smoke] 已有实例在运行（GUI 或另一 smoke），请先退出");
        return 2;
    }
    cv_core::logger::init();
    println!("[smoke] 数据目录: {}", cv_core::dirs::app_dir().display());

    let (cmd_tx, cmd_rx) = mpsc::channel::<Cmd>();
    let (evt_tx, evt_rx) = mpsc::channel::<Event>();
    std::thread::spawn(move || worker::run(cmd_rx, evt_tx));

    let t0 = Instant::now();
    let deadline = || Instant::now() - t0 > Duration::from_secs(150);
    let mut results: Vec<(&'static str, bool, String)> = Vec::new();

    // ---------- 1. 启动 / 必要时导入已安装版 ----------
    let had_profiles = cv_core::dirs::profiles_yaml().exists() && {
        let p = cv_core::model::Profiles::load();
        !p.items.is_empty()
    };
    if !had_profiles {
        println!("[smoke] 无订阅，从已安装的 Clash Verge 导入…");
        cmd_tx.send(Cmd::ImportFromInstalled).unwrap();
    }

    let mut imported = had_profiles;
    let mut core_running = false;
    let mut version = String::new();
    let mut snap: Option<(Vec<String>, std::collections::BTreeMap<String, cv_core::clash_api::ProxyItem>)> = None;
    let mut got_runtime = false;

    while !(imported && core_running && got_runtime && snap.is_some()) {
        if deadline() {
            results.push(("startup", false, format!("超时: imported={imported} core={core_running} runtime={got_runtime} snap={}", snap.is_some())));
            finish(&cmd_tx, &mut results, &evt_rx);
            return 1;
        }
        match evt_rx.recv_timeout(Duration::from_secs(2)) {
            Ok(Event::Init { runtime, .. }) => {
                got_runtime = runtime.is_some();
            }
            Ok(Event::ProfilesChanged(p)) => {
                imported = !p.items.is_empty();
                if imported {
                    // 导入后无 Init 事件，直接看磁盘上的 runtime.yaml
                    got_runtime = cv_core::runtime::load_runtime().is_some();
                }
            }
            Ok(Event::CoreStatus(CoreStatus::Running(pid))) => {
                core_running = true;
                println!("[smoke] 内核运行中 pid={pid}");
            }
            Ok(Event::CoreStatus(CoreStatus::Failed(e))) => {
                results.push(("startup", false, format!("内核启动失败: {e}")));
                finish(&cmd_tx, &mut results, &evt_rx);
                return 1;
            }
            Ok(Event::CoreVersion(v)) => version = v,
            Ok(Event::ProxiesSnapshot { order, proxies }) => {
                if !proxies.is_empty() {
                    snap = Some((order, proxies));
                }
            }
            Ok(Event::Toast { error: true, msg }) => println!("[smoke][toast-err] {msg}"),
            Ok(_) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => {
                println!("[smoke] worker 线程退出");
                break;
            }
        }
    }
    results.push(("startup", core_running && got_runtime, format!("内核 {version} 已连接，运行时配置已生成")));

    // ---------- 2. 运行时配置包含真实订阅 ----------
    let runtime_ok = match cv_core::runtime::load_runtime() {
        Some(v) => {
            let proxies = v.get(&serde_yaml::Value::String("proxies".into()));
            let n = proxies.and_then(|p| p.as_sequence()).map(|s| s.len()).unwrap_or(0);
            n >= 3
        }
        None => false,
    };
    results.push(("runtime-config", runtime_ok, "runtime.yaml 含真实订阅节点（>=3）".into()));

    // ---------- 3. 全组测速 ----------
    let (order, proxies) = snap.clone().unwrap_or_default();
    let group = order.iter().find(|g| proxies.get(*g).map(|p| p.selectable()).unwrap_or(false));
    let Some(group) = group.cloned() else {
        results.push(("delay-test", false, "无 Selector 组".into()));
        finish(&cmd_tx, &mut results, &evt_rx);
        return 1;
    };
    println!("[smoke] 对组 {group} 测速…");
    cmd_tx.send(Cmd::TestGroupDelay(Some(group.clone()))).unwrap();

    let mut delays: Vec<(String, u32)> = Vec::new();
    let t1 = Instant::now();
    loop {
        if t1.elapsed() > Duration::from_secs(90) {
            break;
        }
        match evt_rx.recv_timeout(Duration::from_secs(2)) {
            Ok(Event::ProxiesSnapshot { proxies: px, .. }) => {
                if let Some(g) = px.get(&group) {
                    delays = g
                        .all
                        .iter()
                        .filter_map(|n| px.get(n).map(|p| (n.clone(), p.last_delay().unwrap_or(0))))
                        .collect();
                    if delays.iter().filter(|(_, d)| *d > 0 && *d < 100_000).count() >= 1
                        && g.all.len() > 1
                        && delays.iter().filter(|(_, d)| *d > 0).count() >= g.all.len().min(3)
                    {
                        break; // 大部分节点已有结果
                    }
                }
            }
            Ok(Event::DelayTesting { running: false, .. }) => {
                // 测完再等一拍快照
            }
            Ok(_) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
    }
    let ok_count = delays.iter().filter(|(_, d)| *d > 0 && *d < 100_000).count();
    let delay_ok = ok_count > 0;
    let best = delays
        .iter()
        .filter(|(_, d)| *d > 0 && *d < 100_000)
        .min_by_key(|(_, d)| *d)
        .cloned();
    let detail = format!(
        "组 {group}: {ok_count}/{} 个节点有延迟（示例: {}）",
        delays.len(),
        delays
            .iter()
            .take(5)
            .map(|(n, d)| format!("{n}={}", if *d >= 100_000 { "超时".into() } else { d.to_string() }))
            .collect::<Vec<_>>()
            .join(", ")
    );
    results.push(("delay-test", delay_ok, detail));

    // ---------- 4. 切换节点 ----------
    let node_opt: Option<String> = best
        .map(|(n, _)| n)
        .or_else(|| proxies.get(&group).and_then(|g| g.all.first().cloned()));
    match node_opt {
        Some(node) => {
            let want = node.clone();
            cmd_tx.send(Cmd::SelectProxy { group: group.clone(), name: want.clone() }).unwrap();
            let mut sel_ok = false;
            let t2 = Instant::now();
            while t2.elapsed() < Duration::from_secs(15) {
                match evt_rx.recv_timeout(Duration::from_secs(2)) {
                    Ok(Event::ProxiesSnapshot { proxies: px, .. }) => {
                        if px.get(&group).map(|g| g.now.as_deref() == Some(want.as_str())).unwrap_or(false) {
                            sel_ok = true;
                            break;
                        }
                    }
                    Ok(_) => {}
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(_) => break,
                }
            }
            results.push(("select-node", sel_ok, format!("组 {group} → {want}")));
        }
        None => results.push(("select-node", false, "无可用节点".into())),
    }

    // ---------- 5. TUN 配置生成（不真正启用） ----------
    let (mut v, pf) = (cv_core::model::Verge::load(), cv_core::model::Profiles::load());
    if pf.items.is_empty() {
        results.push(("tun-config", false, "配置为空".into()));
        finish(&cmd_tx, &mut results, &evt_rx);
        return 1;
    }
    v.enable_tun_mode = true;
    let tun_ok = cv_core::runtime::generate_runtime(&v, &pf)
        .ok()
        .and_then(|m| {
            let k_tun = serde_yaml::Value::String("tun".to_string());
            let k_en = serde_yaml::Value::String("enable".to_string());
            m.get(&k_tun)
                .and_then(|t| t.get(&k_en))
                .and_then(|e| e.as_bool())
        })
        .unwrap_or(false);
    results.push(("tun-config", tun_ok, "TUN 开启时 runtime.yaml 生成 tun.enable=true（实际启用需提权）".into()));

    finish(&cmd_tx, &mut results, &evt_rx)
}

fn finish(cmd_tx: &mpsc::Sender<Cmd>, results: &mut Vec<(&'static str, bool, String)>, evt_rx: &mpsc::Receiver<Event>) -> i32 {
    let _ = cmd_tx.send(Cmd::Quit);
    // 等 worker 收尾（内核退出）
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) {
        match evt_rx.recv_timeout(Duration::from_secs(1)) {
            Ok(Event::CoreStatus(CoreStatus::Stopped)) => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    println!("\n===== SMOKE 结果 =====");
    let mut fail = 0;
    for (name, ok, detail) in results.iter() {
        if !step(name, *ok, detail.clone()) {
            fail += 1;
        }
    }
    let code = if fail == 0 { 0 } else { 1 };
    println!("===== {} (退出码 {code}) =====", if fail == 0 { "全部通过" } else { "存在失败" });
    code
}
