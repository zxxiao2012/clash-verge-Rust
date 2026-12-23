use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;

/// mihomo 内核进程管理
pub struct Supervisor {
    child: Option<Child>,
    core_path: Option<PathBuf>,
    /// Windows Job Object：GUI 进程退出/崩溃时内核随之终止，避免孤儿进程
    #[cfg(windows)]
    job: Option<JobHandle>,
}

#[cfg(windows)]
struct JobHandle(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for JobHandle {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn create_kill_on_close_job() -> Option<JobHandle> {
    use windows_sys::Win32::System::JobObjects::{
        CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ) == 0
        {
            windows_sys::Win32::Foundation::CloseHandle(job);
            return None;
        }
        Some(JobHandle(job))
    }
}

impl Supervisor {
    pub fn new() -> Self {
        Self {
            child: None,
            core_path: None,
            #[cfg(windows)]
            job: create_kill_on_close_job(),
        }
    }

    pub fn set_core_path(&mut self, path: PathBuf) {
        self.core_path = Some(path);
    }

    pub fn core_path(&self) -> Option<&Path> {
        self.core_path.as_deref()
    }

    /// 进程是否仍在运行（并回收已退出的句柄）
    pub fn running(&mut self) -> bool {
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(Some(_)) => { self.child = None; false }
                Ok(None) => true,
                Err(_) => { self.child = None; false }
            }
        } else {
            false
        }
    }

    pub fn pid(&self) -> Option<u32> {
        self.child.as_ref().and_then(|c| c.id())
    }

    #[cfg(windows)]
    fn build_cmd(core: &Path, dir: &Path, cfg: &Path) -> Command {
        let mut cmd = Command::new(core);
        cmd.args(["-d", &dir.to_string_lossy(), "-f", &cfg.to_string_lossy()])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        cmd
    }

    #[cfg(not(windows))]
    fn build_cmd(core: &Path, dir: &Path, cfg: &Path) -> Command {
        let mut cmd = Command::new(core);
        cmd.args(["-d", &dir.to_string_lossy(), "-f", &cfg.to_string_lossy()])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        // 独立进程组：本进程退出/崩溃时可 kill 整组，避免孤儿
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.as_std_mut().process_group(0);
        }
        cmd
    }

    /// 启动内核，返回 pid；stdout/stderr 每行发送到 log_tx
    pub async fn start(
        &mut self,
        dir: &Path,
        cfg: &Path,
        log_tx: mpsc::UnboundedSender<String>,
    ) -> Result<u32> {
        if self.running() {
            anyhow::bail!("内核已在运行");
        }
        let core = self
            .core_path
            .clone()
            .ok_or_else(|| anyhow::anyhow!("未找到 mihomo 内核（请在设置中指定内核路径或复制已安装内核）"))?;
        if !core.is_file() {
            anyhow::bail!("内核文件不存在: {}", core.display());
        }
        let mut child = Self::build_cmd(&core, dir, cfg).spawn()
            .with_context(|| format!("启动内核失败: {}", core.display()))?;
        let pid = child.id().unwrap_or(0);
        // 挂到 Job Object：本进程（含 GUI）退出时内核自动终止
        #[cfg(windows)]
        if let Some(pid) = child.id() {
            if let Some(job) = &self.job {
                unsafe {
                    use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
                    use windows_sys::Win32::System::Threading::OpenProcess;
                    const PROCESS_SET_QUOTA: u32 = 0x0100;
                    const PROCESS_TERMINATE: u32 = 0x0001;
                    let proc = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
                    if !proc.is_null() {
                        AssignProcessToJobObject(job.0, proc);
                        windows_sys::Win32::Foundation::CloseHandle(proc);
                    }
                }
            }
        }
        if let Some(stdout) = child.stdout.take() {
            let tx = log_tx.clone();
            tokio::spawn(async move {
                use tokio::io::{AsyncBufReadExt, BufReader};
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let _ = tx.send(line);
                }
            });
        }
        if let Some(stderr) = child.stderr.take() {
            tokio::spawn(async move {
                use tokio::io::{AsyncBufReadExt, BufReader};
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let _ = log_tx.send(line);
                }
            });
        }
        self.child = Some(child);
        Ok(pid)
    }

    pub async fn stop(&mut self) -> Result<()> {
        if let Some(mut child) = self.child.take() {
            #[cfg(unix)]
            if let Some(pid) = child.id() {
                // 先对整个进程组发 TERM，等子进程退出，超时再 KILL 整组
                unsafe {
                    libc::kill(-(pid as i32), libc::SIGTERM);
                }
                for _ in 0..20 {
                    if matches!(child.try_wait(), Ok(Some(_))) {
                        return Ok(());
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
                unsafe {
                    libc::kill(-(pid as i32), libc::SIGKILL);
                }
            }
            let _ = child.kill().await;
        }
        Ok(())
    }
}
