// Clash Verge Cust 服务模式（Windows）
// 系统服务承载 mihomo 内核（SYSTEM 权限，TUN 无需应用整体提权）。
// 控制协议：本地 HTTP 127.0.0.1:33211，Bearer token（C:\ProgramData\clash-verge-cust\service.json）
//   GET  /version  → {"version":"1"}
//   GET  /status   → {"running":bool,"pid":u32|null}
//   POST /start    → {"core_path","work_dir","config_path"}
//   POST /stop
// 命令行：--install / --uninstall / --run（控制台调试）

#[cfg(windows)]
mod imp {
    use anyhow::{Context, Result};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::process::{Child, Command};
    use std::sync::Mutex;
    use std::time::Duration;

    use windows_service::{
        service::{ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode, ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType},
        service_control_handler::{self, ServiceControlHandlerResult},
        service_dispatcher,
        service_manager::{ServiceManager, ServiceManagerAccess},
    };

    const SERVICE_NAME: &str = "clash_verge_cust_service";
    const SERVICE_DISPLAY: &str = "Clash Verge Cust Service";
    const PORT: u16 = 33211;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    static CHILD: Mutex<Option<Child>> = Mutex::new(None);
    static JOB: Mutex<Option<usize>> = Mutex::new(None); // Job 句柄（保活防孤儿内核）

    fn config_dir() -> PathBuf {
        let base = std::env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".into());
        PathBuf::from(base).join("clash-verge-cust")
    }

    fn write_service_json() {
        let dir = config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let token = gen_token();
        let body = format!(r#"{{"port":{PORT},"token":"{token}"}}"#);
        let _ = std::fs::write(dir.join("service.json"), body);
    }

    fn gen_token() -> String {
        use std::collections::hash_map::RandomState;
        use std::hash::{BuildHasher, Hasher};
        let mut h = RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        h.write_u32(std::process::id());
        format!("{:016x}{:016x}", h.finish(), h.finish().wrapping_mul(0x9E3779B97F4A7C15))
    }

    // ---- Job Object：内核随服务进程崩溃/停止而死 ----
    fn create_job() -> Option<usize> {
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, SetInformationJobObject, JobObjectExtendedLimitInformation,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 { return None; }
            Some(job as usize)
        }
    }

    fn assign_job(handle: usize, pid: u32) -> bool {
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};
        unsafe {
            let h = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if h.is_null() { return false; }
            let ok = AssignProcessToJobObject(handle as _, h);
            windows_sys::Win32::Foundation::CloseHandle(h);
            ok != 0
        }
    }

    // ---- HTTP 服务器 ----
    fn handle_conn(mut stream: std::net::TcpStream, token: &str) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
        let mut buf = Vec::new();
        let mut tmp = [0u8; 2048];
        // 读到头部结束
        let header_end = loop {
            match stream.read(&mut tmp) {
                Ok(0) => return,
                Ok(n) => {
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(p) = find_sub(&buf, b"\r\n\r\n") { break p; }
                    if buf.len() > 64 * 1024 { return; }
                }
                Err(_) => return,
            }
        };
        let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
        let mut lines = head.lines();
        let req_line = lines.next().unwrap_or_default().to_string();
        let mut content_length = 0usize;
        let mut auth_ok = false;
        for l in lines {
            let lower = l.to_ascii_lowercase();
            if let Some(v) = lower.strip_prefix("content-length:") {
                content_length = v.trim().parse().unwrap_or(0);
            }
            if lower.starts_with("authorization:") {
                if l.contains(token) { auth_ok = true; }
            }
        }
        let mut body = buf[header_end + 4..].to_vec();
        while body.len() < content_length {
            match stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => body.extend_from_slice(&tmp[..n]),
                Err(_) => break,
            }
        }
        let parts: Vec<&str> = req_line.split_whitespace().collect();
        let (method, path) = (parts.first().copied().unwrap_or(""), parts.get(1).copied().unwrap_or(""));

        let (code, resp) = match (method, path.split('?').next().unwrap_or("")) {
            ("GET", "/version") => (200, r#"{"version":"1"}"#.to_string()),
            ("GET", "/status") if auth_ok => {
                let g = CHILD.lock().unwrap();
                match g.as_ref().map(|c| c.id()) {
                    Some(pid) => (200, format!(r#"{{"running":true,"pid":{pid}}}"#)),
                    None => (200, r#"{"running":false,"pid":null}"#.to_string()),
                }
            }
            ("POST", "/start") if auth_ok => {
                match start_core(&body) {
                    Ok(pid) => (200, format!(r#"{{"ok":true,"pid":{pid}}}"#)),
                    Err(e) => (200, format!(r#"{{"ok":false,"error":"{}"}}"#, e.to_string().replace('"', "'"))),
                }
            }
            ("POST", "/stop") if auth_ok => {
                stop_core();
                (200, r#"{"ok":true}"#.to_string())
            }
            (_, "/start") | (_, "/stop") | (_, "/status") => (401, r#"{"error":"unauthorized"}"#.to_string()),
            _ => (404, r#"{"error":"not found"}"#.to_string()),
        };
        let out = format!(
            "HTTP/1.1 {code} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp}",
            resp.len()
        );
        let _ = stream.write_all(out.as_bytes());
        let _ = stream.flush();
    }

    fn find_sub(hay: &[u8], needle: &[u8]) -> Option<usize> {
        hay.windows(needle.len()).position(|w| w == needle)
    }

    #[derive(serde::Deserialize)]
    struct StartReq {
        core_path: String,
        work_dir: String,
        config_path: String,
    }

    fn start_core(body: &[u8]) -> Result<u32> {
        stop_core();
        let req: StartReq = serde_json::from_slice(body).context("bad json")?;
        let child = Command::new(&req.core_path)
            .arg("-d").arg(&req.work_dir)
            .arg("-f").arg(&req.config_path)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(std::process::Stdio::null())
            .spawn()
            .with_context(|| format!("spawn {} failed", req.core_path))?;
        let pid = child.id();
        if let Some(job) = *JOB.lock().unwrap() {
            assign_job(job, pid);
        }
        *CHILD.lock().unwrap() = Some(child);
        Ok(pid)
    }

    fn stop_core() {
        if let Some(mut c) = CHILD.lock().unwrap().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    fn run_server() {
        write_service_json();
        let token = std::fs::read_to_string(config_dir().join("service.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v["token"].as_str().map(str::to_string))
            .unwrap_or_default();
        if JOB.lock().unwrap().is_none() {
            *JOB.lock().unwrap() = create_job();
        }
        let listener = match TcpListener::bind(("127.0.0.1", PORT)) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("bind 127.0.0.1:{PORT} failed: {e}");
                return;
            }
        };
        for conn in listener.incoming() {
            match conn {
                Ok(s) => handle_conn(s, &token),
                Err(_) => continue,
            }
        }
    }

    // ---- Windows 服务框架 ----
    #[allow(non_snake_case)]
    extern "system" fn ffi_service_main(_argc: u32, _argv: *mut *mut u16) {
        let _ = run_service();
    }

    fn run_service() -> Result<()> {
        let (tx_stop, rx_stop) = std::sync::mpsc::channel::<()>();
        let status_handle = service_control_handler::register(SERVICE_NAME, move |control| {
            match control {
                ServiceControl::Stop => {
                    let _ = tx_stop.send(());
                    ServiceControlHandlerResult::NoError
                }
                ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
                _ => ServiceControlHandlerResult::NotImplemented,
            }
        })?;
        let mk_status = |state| ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: ServiceControlAccept::STOP,
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 1,
            wait_hint: Duration::from_secs(5),
            process_id: None,
        };

        status_handle.set_service_status(mk_status(ServiceState::StartPending))?;
        // HTTP 服务器在独立线程（服务主循环阻塞等待 Stop）
        std::thread::spawn(run_server);
        status_handle.set_service_status(mk_status(ServiceState::Running))?;

        // 阻塞直到收到 Stop
        let _ = rx_stop.recv();
        stop_core();
        status_handle.set_service_status(mk_status(ServiceState::Stopped))?;
        Ok(())
    }

    pub fn main() -> Result<()> {
        let args: Vec<String> = std::env::args().collect();
        match args.get(1).map(String::as_str) {
            Some("--install") => install(),
            Some("--uninstall") => uninstall(),
            Some("--run") => { run_server(); Ok(()) }
            _ => {
                // 服务调度失败（交互会话直接启动）时退回控制台模式
                service_dispatcher::start(SERVICE_NAME, ffi_service_main)
                    .map_err(anyhow::Error::new)?;
                Ok(())
            }
        }
    }

    fn install() -> Result<()> {
        write_service_json();
        let manager = ServiceManager::local_computer(
            None::<&str>,
            ServiceManagerAccess::CREATE_SERVICE | ServiceManagerAccess::CONNECT,
        )?;
        let exe = std::env::current_exe()?;
        let info = ServiceInfo {
            name: SERVICE_NAME.into(),
            display_name: SERVICE_DISPLAY.into(),
            service_type: ServiceType::OWN_PROCESS,
            start_type: ServiceStartType::AutoStart,
            error_control: ServiceErrorControl::Normal,
            executable_path: exe,
            launch_arguments: vec![],
            dependencies: vec![],
            account_name: None,
            account_password: None,
        };
        let svc = manager.create_service(
            &info,
            ServiceAccess::QUERY_STATUS | ServiceAccess::START | ServiceAccess::CHANGE_CONFIG,
        )?;
        let _ = svc.set_description("Clash Verge Cust 内核管理服务（mihomo 以 SYSTEM 运行，TUN 免应用提权）");
        svc.start::<&str>(&[])?;
        println!("服务已安装并启动（端口 {PORT}）");
        Ok(())
    }

    fn uninstall() -> Result<()> {
        let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?;
        let svc = manager.open_service(SERVICE_NAME, ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE)?;
        let running = matches!(
            svc.query_status().map(|s| s.current_state),
            Ok(ServiceState::StartPending) | Ok(ServiceState::Running)
        );
        if running {
            svc.stop()?;
            for _ in 0..30 {
                if let Ok(s) = svc.query_status() {
                    if s.current_state == ServiceState::Stopped { break; }
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        svc.delete()?;
        let _ = std::fs::remove_file(config_dir().join("service.json"));
        println!("服务已卸载");
        Ok(())
    }
}

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    if let Err(e) = imp::main() {
        eprintln!("cv-service: {e:#}");
        std::process::exit(1);
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    // 服务模式仅 Windows
}
