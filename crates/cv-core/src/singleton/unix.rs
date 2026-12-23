//! 单实例（Unix 锁文件 flock）
use std::sync::atomic::{AtomicBool, Ordering};

static ACQUIRED: AtomicBool = AtomicBool::new(false);

/// 尝试获取锁文件；retry_ms > 0 时循环重试（用于提权重启场景）
pub fn acquire(name: &str, retry_ms: u64) -> bool {
    use std::os::fd::AsRawFd;
    let path = crate::dirs::app_dir().join(format!("{name}.lock"));
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(retry_ms.max(1));
    loop {
        if let Ok(file) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path) {
            let fd = file.as_raw_fd();
            let ok = unsafe { libc::flock(fd, libc::LOCK_EX | libc::LOCK_NB) } == 0;
            if ok {
                // 持有文件与锁到进程退出
                std::mem::forget(file);
                ACQUIRED.store(true, Ordering::SeqCst);
                return true;
            }
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}
