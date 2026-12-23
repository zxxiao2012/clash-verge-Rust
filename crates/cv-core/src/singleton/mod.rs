//! 单实例互斥（跨平台）
//! - Windows: 命名互斥体
//! - Unix:    锁文件 flock
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod imp;
#[cfg(unix)]
#[path = "unix.rs"]
mod imp;
#[cfg(not(any(target_os = "windows", unix)))]
#[path = "other.rs"]
mod imp;

pub use imp::acquire;
