//! 单实例（Windows 命名互斥体）
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

static ACQUIRED: AtomicBool = AtomicBool::new(false);
/// 持有互斥体句柄到进程退出（永不关闭）
static HANDLE: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

/// 尝试获取全局命名互斥体；retry_ms > 0 时循环重试（用于提权重启场景，旧实例退出需要时间）
pub fn acquire(name: &str, retry_ms: u64) -> bool {
    use windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS;
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(retry_ms.max(1));
    loop {
        unsafe {
            let handle = CreateMutexW(std::ptr::null(), 0, wide.as_ptr());
            let err = windows_sys::Win32::Foundation::GetLastError();
            if !handle.is_null() && err != ERROR_ALREADY_EXISTS {
                HANDLE.store(handle, Ordering::SeqCst);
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
