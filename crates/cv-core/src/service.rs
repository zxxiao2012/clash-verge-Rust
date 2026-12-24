//! 服务模式客户端：与 cv-service（Windows 服务，127.0.0.1:33211）通信。
#![cfg(windows)]

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use std::time::Duration;

pub const SERVICE_PORT: u16 = 33211;

pub struct ServiceClient {
    http: reqwest::blocking::Client,
    token: String,
}

#[derive(serde::Deserialize, Debug, Clone)]
pub struct CoreStatus {
    pub running: bool,
    pub pid: Option<u32>,
}

impl ServiceClient {
    /// 连接服务：读取 C:\ProgramData\clash-verge-cust\service.json 获取 token。
    pub fn connect() -> Result<Self> {
        let base = std::env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".into());
        let cfg = std::fs::read_to_string(PathBuf::from(base).join("clash-verge-cust").join("service.json"))
            .context("service.json 不存在（服务未安装？）")?;
        let v: serde_json::Value = serde_json::from_str(&cfg)?;
        let token = v["token"].as_str().unwrap_or_default().to_string();
        let http = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()?;
        Ok(Self { http, token })
    }

    pub fn alive(&self) -> bool {
        self.get::<serde_json::Value>("/version").is_ok()
    }

    pub fn status(&self) -> Result<CoreStatus> {
        self.get("/status")
    }

    pub fn start_core(&self, core_path: &str, work_dir: &str, config_path: &str) -> Result<u32> {
        let body = serde_json::json!({
            "core_path": core_path,
            "work_dir": work_dir,
            "config_path": config_path,
        });
        let v = self.post("/start", body)?;
        if v["ok"].as_bool().unwrap_or(false) {
            Ok(v["pid"].as_u64().unwrap_or(0) as u32)
        } else {
            Err(anyhow!("{}", v["error"].as_str().unwrap_or("start 失败")))
        }
    }

    pub fn stop_core(&self) -> Result<()> {
        self.post("/stop", serde_json::json!({}))?;
        Ok(())
    }

    fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T> {
        let url = format!("http://127.0.0.1:{SERVICE_PORT}{path}");
        let resp = self
            .http
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.token))
            .send()
            .with_context(|| format!("GET {path}"))?;
        resp.json().with_context(|| format!("GET {path} 响应解析"))
    }

    fn post(&self, path: &str, body: serde_json::Value) -> Result<serde_json::Value> {
        let url = format!("http://127.0.0.1:{SERVICE_PORT}{path}");
        let resp = self
            .http
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.token))
            .json(&body)
            .send()
            .with_context(|| format!("POST {path}"))?;
        resp.json().with_context(|| format!("POST {path} 响应解析"))
    }
}

/// 定位 cv-service.exe：应用同目录 → 数据目录。
pub fn locate_service_exe() -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = vec![];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            cands.push(dir.join("cv-service.exe"));
        }
    }
    cands.push(crate::dirs::app_dir().join("cv-service.exe"));
    cands.into_iter().find(|p| p.exists())
}
