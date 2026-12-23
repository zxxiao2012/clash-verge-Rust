use once_cell::sync::OnceCell;
use parking_lot::Mutex;
use std::fs::OpenOptions;
use std::io::Write;

static FILE: OnceCell<Option<Mutex<std::fs::File>>> = OnceCell::new();

pub fn init() {
    let path = crate::dirs::logs_dir().join(format!("app-{}.log", chrono::Local::now().format("%Y%m%d")));
    let file = OpenOptions::new().create(true).append(true).open(path).ok();
    let _ = FILE.set(file.map(Mutex::new));
}

pub fn log(level: &str, msg: &str) {
    let line = format!(
        "{} [{}] {}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        level,
        msg.replace('\n', " ")
    );
    if let Some(Some(f)) = FILE.get() {
        let _ = f.lock().write_all(line.as_bytes());
    }
    eprintln!("{line}");
}

#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => { $crate::logger::log("INFO", &format!($($arg)*)) };
}

#[macro_export]
macro_rules! log_error {
    ($($arg:tt)*) => { $crate::logger::log("ERROR", &format!($($arg)*)) };
}
