use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;

/// mihomo external-controller 客户端
#[derive(Clone)]
pub struct ClashClient {
    pub base: String,
    pub secret: String,
    http: reqwest::Client,
}

impl ClashClient {
    pub fn new(addr: &str, secret: &str) -> Self {
        Self {
            base: format!("http://{addr}"),
            secret: secret.to_string(),
            http: reqwest::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(15))
                .build()
                .expect("reqwest client"),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.http
            .get(self.url(path))
            .header("Authorization", format!("Bearer {}", self.secret))
    }

    fn put(&self, path: &str) -> reqwest::RequestBuilder {
        self.http
            .put(self.url(path))
            .header("Authorization", format!("Bearer {}", self.secret))
    }

    fn patch(&self, path: &str) -> reqwest::RequestBuilder {
        self.http
            .patch(self.url(path))
            .header("Authorization", format!("Bearer {}", self.secret))
    }

    fn delete(&self, path: &str) -> reqwest::RequestBuilder {
        self.http
            .delete(self.url(path))
            .header("Authorization", format!("Bearer {}", self.secret))
    }

    pub async fn version(&self) -> Result<Version> {
        let v = self.get("/version").send().await?.error_for_status()?.json::<Version>().await?;
        Ok(v)
    }

    pub async fn proxies(&self) -> Result<BTreeMap<String, ProxyItem>> {
        let r = self.get("/proxies").send().await?.error_for_status()?;
        let v: ProxiesResp = r.json().await?;
        Ok(v.proxies)
    }

    pub async fn select_proxy(&self, group: &str, name: &str) -> Result<()> {
        let body = serde_json::json!({ "name": name });
        let resp = self.put(&format!("/proxies/{}", urlencode(group)))
            .json(&body)
            .send()
            .await?;
        // 204 成功
        if resp.status().is_success() {
            Ok(())
        } else {
            Err(anyhow::anyhow!("切换 {} 失败: {}", group, resp.status()))
        }
    }

    pub async fn delay(&self, name: &str, url: &str, timeout_ms: u32) -> Result<u32> {
        let path = format!(
            "/proxies/{}/delay?timeout={}&url={}",
            urlencode(name),
            timeout_ms,
            urlencode(url)
        );
        let resp = self.get(&path).send().await?;
        if resp.status().is_success() {
            let v: DelayResp = resp.json().await?;
            Ok(v.delay)
        } else {
            Err(anyhow::anyhow!("超时"))
        }
    }

    pub async fn connections(&self) -> Result<ConnectionsSnapshot> {
        let v = self.get("/connections").send().await?.error_for_status()?.json::<ConnectionsSnapshot>().await?;
        Ok(v)
    }

    pub async fn rules(&self) -> Result<Vec<RuleItem>> {
        #[derive(serde::Deserialize)]
        struct RulesResp {
            #[serde(default)]
            rules: Vec<RuleItem>,
        }
        let v = self.get("/rules").send().await?.error_for_status()?.json::<RulesResp>().await?;
        Ok(v.rules)
    }

    pub async fn provider_rules(&self) -> Result<serde_json::Value> {
        let v = self.get("/providers/rules").send().await?.error_for_status()?.json::<serde_json::Value>().await?;
        Ok(v)
    }

    pub async fn close_connection(&self, id: &str) -> Result<()> {
        self.delete(&format!("/connections/{}", urlencode(id))).send().await?;
        Ok(())
    }

    pub async fn close_all_connections(&self) -> Result<()> {
        self.delete("/connections").send().await?;
        Ok(())
    }

    pub async fn patch_configs(&self, body: serde_json::Value) -> Result<()> {
        self.patch("/configs").json(&body).send().await?.error_for_status()?;
        Ok(())
    }

    pub async fn reload_configs(&self, path: &str) -> Result<()> {
        let body = serde_json::json!({ "path": path, "payload": "" });
        let resp = self.put("/configs?force=true").json(&body).send().await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(anyhow::anyhow!("热重载失败({status}): {text}"));
        }
        Ok(())
    }

    /// 建立已鉴权的 WebSocket 连接（mihomo 支持 ?token= 查询参数）
    pub async fn websocket(&self, path: &str) -> Result<tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>> {
        let url = format!("ws://{}{}?token={}", self.base.trim_start_matches("http://"), path, urlencode(&self.secret));
        let (stream, _) = tokio_tungstenite::connect_async(url).await?;
        Ok(stream)
    }

    /// GET /logs 流式响应（返回 Response，调用方用 bytes_stream 逐行读）
    pub async fn logs_stream(&self, level: &str) -> Result<reqwest::Response> {
        let resp = self
            .get(&format!("/logs?level={}", level))
            .timeout(Duration::from_secs(3600 * 24))
            .send()
            .await?
            .error_for_status()?;
        Ok(resp)
    }
}

pub fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Version {
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ProxiesResp {
    pub proxies: BTreeMap<String, ProxyItem>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct ProxyItem {
    #[serde(default)]
    pub r#type: String,
    #[serde(default)]
    pub now: Option<String>,
    #[serde(default)]
    pub all: Vec<String>,
    #[serde(default)]
    pub history: Vec<DelayHistory>,
    #[serde(default)]
    pub udp: bool,
    #[serde(default)]
    pub alive: Option<bool>,
}

impl ProxyItem {
    pub fn last_delay(&self) -> Option<u32> {
        self.history.last().map(|h| h.delay).filter(|d| *d > 0)
    }
    pub fn is_group(&self) -> bool {
        matches!(self.r#type.as_str(), "Selector" | "URLTest" | "Fallback" | "LoadBalance" | "Relay")
    }
    pub fn selectable(&self) -> bool {
        self.r#type == "Selector"
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DelayHistory {
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default)]
    pub delay: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DelayResp {
    pub delay: u32,
    #[serde(default)]
    pub mean_delay: Option<u32>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct ConnectionsSnapshot {
    #[serde(default, rename = "downloadTotal")]
    pub download_total: f64,
    #[serde(default, rename = "uploadTotal")]
    pub upload_total: f64,
    #[serde(default)]
    pub memory: f64,
    #[serde(default)]
    pub connections: Vec<ConnItem>,
    #[serde(default)]
    pub alive: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ConnItem {
    pub id: String,
    #[serde(default)]
    pub metadata: ConnMeta,
    #[serde(default)]
    pub upload: f64,
    #[serde(default)]
    pub download: f64,
    #[serde(default)]
    pub start: String,
    #[serde(default)]
    pub chains: Vec<String>,
    #[serde(default)]
    pub rule: String,
    #[serde(default, rename = "rulePayload")]
    pub rule_payload: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct ConnMeta {
    #[serde(default)]
    pub network: String,
    #[serde(default)]
    pub r#type: String,
    #[serde(default, rename = "sourceIP")]
    pub source_ip: String,
    #[serde(default, rename = "destinationIP")]
    pub destination_ip: String,
    #[serde(default, rename = "sourcePort")]
    pub source_port: String,
    #[serde(default, rename = "destinationPort")]
    pub destination_port: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub process: String,
    #[serde(default, rename = "processPath")]
    pub process_path: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RuleItem {
    #[serde(rename = "type")]
    pub rule_type: String,
    #[serde(default)]
    pub payload: String,
    #[serde(default)]
    pub proxy: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct TrafficMsg {
    #[serde(default)]
    pub up: f64,
    #[serde(default)]
    pub down: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LogMsg {
    #[serde(default)]
    pub r#type: String,
    #[serde(default)]
    pub payload: String,
}
