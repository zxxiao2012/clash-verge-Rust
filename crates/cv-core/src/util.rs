use rand::Rng;

pub fn gen_uid() -> String {
    use rand::distributions::{Alphanumeric, DistString};
    let mut rng = rand::thread_rng();
    Alphanumeric.sample_string(&mut rng, 12)
}

pub fn gen_secret() -> String {
    let rng = rand::thread_rng();
    let bytes: Vec<u8> = rng.sample_iter(rand::distributions::Standard).take(8).collect();
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn fmt_bytes(n: f64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut v = n.max(0.0);
    let mut i = 0u32;
    while v >= 1024.0 && i < UNITS.len() as u32 - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{:.0} B", v) } else { format!("{:.2} {}", v, UNITS[i as usize]) }
}

pub fn fmt_speed(bytes_per_sec: f64) -> String {
    format!("{}/s", fmt_bytes(bytes_per_sec))
}

pub fn fmt_ts(ts: i64) -> String {
    if ts <= 0 { return "—".into(); }
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "—".into())
}

pub fn now_ts() -> i64 {
    chrono::Local::now().timestamp()
}

/// 解析订阅响应头 subscription-userinfo: upload=..; download=..; total=..; expire=..
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct SubInfo {
    pub upload: i64,
    pub download: i64,
    pub total: i64,
    pub expire: i64,
}

pub fn parse_subinfo(header: &str) -> SubInfo {
    let mut info = SubInfo::default();
    for kv in header.split(';') {
        let mut it = kv.splitn(2, '=');
        let k = it.next().unwrap_or("").trim().to_lowercase();
        let v = it.next().unwrap_or("").trim().to_string();
        if v.is_empty() { continue; }
        let val: i64 = v.parse().unwrap_or(0);
        match k.as_str() {
            "upload" => info.upload = val,
            "download" => info.download = val,
            "total" => info.total = val,
            "expire" => info.expire = val,
            _ => {}
        }
    }
    info
}

pub fn open_in_explorer(path: &std::path::Path) {
    let _ = std::process::Command::new("explorer")
        .arg(path)
        .spawn();
}

pub fn open_url(url: &str) {
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .creation_flags_windows();
}

trait CreateFlags {
    fn creation_flags_windows(&mut self) -> &mut Self;
}

impl CreateFlags for std::process::Command {
    #[cfg(windows)]
    fn creation_flags_windows(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        self
    }
    #[cfg(not(windows))]
    fn creation_flags_windows(&mut self) -> &mut Self { self }
}
