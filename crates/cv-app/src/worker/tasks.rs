use crate::worker::msgs::Event;
use cv_core::clash_api::{ClashClient, ConnectionsSnapshot, LogMsg, TrafficMsg};
use futures_util::StreamExt;
use parking_lot::RwLock;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use std::sync::mpsc::Sender as StdSender;

/// 后台共享缓存：代理快照 + 组顺序（GUI 事件之外，测速任务也用它）
pub struct Shared {
    pub proxies: RwLock<BTreeMap<String, cv_core::clash_api::ProxyItem>>,
    pub order: RwLock<Vec<String>>,
}

impl Shared {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            proxies: RwLock::new(BTreeMap::new()),
            order: RwLock::new(Vec::new()),
        })
    }
}

type EvtTx = StdSender<Event>;

/// /proxies 轮询（2s）
pub fn spawn_proxies_poll(api: ClashClient, shared: Arc<Shared>, evt: EvtTx) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(2));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tick.tick().await;
            if let Ok(p) = api.proxies().await {
                let order = shared.order.read().clone();
                *shared.proxies.write() = p.clone();
                let _ = evt.send(Event::ProxiesSnapshot { order, proxies: p });
            }
        }
    })
}

/// /traffic WebSocket（实时速度）
pub fn spawn_traffic_ws(api: ClashClient, evt: EvtTx) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            match api.websocket("/traffic").await {
                Ok(ws) => {
                    let mut ws = ws;
                    while let Some(Ok(msg)) = ws.next().await {
                        if let Ok(text) = msg.into_text() {
                            if let Ok(t) = serde_json::from_str::<TrafficMsg>(&text) {
                                let _ = evt.send(Event::Traffic { up: t.up, down: t.down });
                            }
                        }
                    }
                }
                Err(_) => {}
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    })
}

/// /connections WebSocket（连接表 + 总量 + 内存）
pub fn spawn_connections_ws(api: ClashClient, evt: EvtTx) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            match api.websocket("/connections").await {
                Ok(ws) => {
                    let mut ws = ws;
                    while let Some(Ok(msg)) = ws.next().await {
                        let text = match msg.into_text() {
                            Ok(t) => t,
                            Err(_) => continue,
                        };
                        if let Ok(snap) = serde_json::from_str::<ConnectionsSnapshot>(&text) {
                            let _ = evt.send(Event::Connections(snap));
                        }
                    }
                }
                Err(_) => {}
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    })
}

/// /logs HTTP 流（内核日志）
pub fn spawn_logs_stream(api: ClashClient, evt: EvtTx, level: Arc<RwLock<String>>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            let lv = level.read().clone();
            if let Ok(resp) = api.logs_stream(&lv).await {
                let mut stream = resp.bytes_stream();
                let mut buf = Vec::new();
                while let Some(chunk) = stream.next().await {
                    let chunk = match chunk { Ok(c) => c, Err(_) => break };
                    buf.extend_from_slice(&chunk);
                    while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                        let line: Vec<u8> = buf.drain(..=pos).collect();
                        let line = String::from_utf8_lossy(&line).trim().to_string();
                        if line.is_empty() { continue; }
                        if let Ok(m) = serde_json::from_str::<LogMsg>(&line) {
                            let _ = evt.send(Event::ClashLog { level: m.r#type, payload: m.payload });
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    })
}

/// /rules 轮询（10s，规则页数据源）
pub fn spawn_rules_poll(api: ClashClient, evt: EvtTx) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(10));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tick.tick().await;
            if let Ok(rules) = api.rules().await {
                let _ = evt.send(Event::Rules(rules));
            }
        }
    })
}

/// 内核 stdout/stderr → 事件
pub fn spawn_core_log_forward(mut rx: tokio::sync::mpsc::UnboundedReceiver<String>, evt: EvtTx) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while let Some(line) = rx.recv().await {
            let _ = evt.send(Event::CoreLog(line));
        }
    })
}
