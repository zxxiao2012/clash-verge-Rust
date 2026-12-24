mod msgs;
mod tasks;

pub use msgs::{Cmd, CoreStatus, Event};
use tasks::Shared;

use cv_core::clash_api::{ClashClient, DelayHistory};
use cv_core::model::{ProfileItem, ProfileOption, ProfileSelected, Profiles, Verge};
use cv_core::runtime::{group_order, listen_keys_changed, write_runtime};
use cv_core::supervisor::Supervisor;
use cv_core::sysproxy;
use cv_core::{dirs, util};
use parking_lot::RwLock;
use serde_yaml::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

pub fn run(cmd_rx: std::sync::mpsc::Receiver<Cmd>, evt_tx: std::sync::mpsc::Sender<Event>) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to build tokio runtime");
    rt.block_on(async move {
        let (tcmd_tx, mut tcmd_rx) = mpsc::unbounded_channel::<Cmd>();
        tokio::task::spawn_blocking(move || {
            while let Ok(c) = cmd_rx.recv() {
                if tcmd_tx.send(c).is_err() {
                    break;
                }
            }
        });
        let mut w = Worker::new(evt_tx);
        w.init().await;
        let mut tick = tokio::time::interval(Duration::from_secs(20));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                cmd = tcmd_rx.recv() => {
                    match cmd {
                        Some(c) => if w.handle(c).await { break; },
                        None => break,
                    }
                }
                _ = tick.tick() => w.on_tick().await,
            }
        }
        w.shutdown().await;
    });
}

struct Worker {
    evt: std::sync::mpsc::Sender<Event>,
    verge: Verge,
    profiles: Profiles,
    runtime: Option<Value>,
    sup: Supervisor,
    api: ClashClient,
    shared: Arc<Shared>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
    core_want_run: bool,
    restart_attempts: u32,
    core_log_tx: mpsc::UnboundedSender<String>,
    log_level: Arc<RwLock<String>>,
    /// 系统代理是否由本进程设置（只有所有者才允许清除，避免误清原版等其他代理软件）
    sysproxy_owned: bool,
    /// 当前内核是否经服务模式（cv-service）运行
    core_via_service: bool,
}

impl Worker {
    fn new(evt: std::sync::mpsc::Sender<Event>) -> Self {
        let verge = Verge::load();
        // 首次运行：立即落盘（固化 EC secret 等设置）
        if !verge.path().exists() {
            let _ = verge.save();
        }
        let profiles = Profiles::load();
        let api = Self::build_api(&verge);
        let (core_log_tx, core_log_rx) = mpsc::unbounded_channel();
        let _ = tasks::spawn_core_log_forward(core_log_rx, evt.clone());
        let mut sup = Supervisor::new();
        if let Some(core) = dirs::locate_core(verge.core_path.as_deref()) {
            sup.set_core_path(core);
        }
        Self {
            evt,
            verge,
            profiles,
            runtime: None,
            sup,
            api,
            shared: Shared::new(),
            tasks: Vec::new(),
            core_want_run: false,
            restart_attempts: 0,
            core_log_tx,
            log_level: Arc::new(RwLock::new("info".into())),
            sysproxy_owned: false,
            core_via_service: false,
        }
    }

    fn build_api(verge: &Verge) -> ClashClient {
        let addr = verge.ec_addr().replace("0.0.0.0", "127.0.0.1");
        ClashClient::new(&addr, &verge.external_controller_secret)
    }

    fn toast(&self, error: bool, msg: impl Into<String>) {
        let _ = self.evt.send(Event::Toast { error, msg: msg.into() });
    }

    fn push_profiles(&self) {
        let _ = self.evt.send(Event::ProfilesChanged(self.profiles.clone()));
    }

    fn push_verge(&self) {
        let _ = self.evt.send(Event::VergeChanged(self.verge.clone()));
    }

    fn push_proxies_snapshot(&self) {
        let proxies = self.shared.proxies.read().clone();
        let order = self.shared.order.read().clone();
        let _ = self.evt.send(Event::ProxiesSnapshot { order, proxies });
    }

    async fn init(&mut self) {
        // 初始 runtime
        match write_runtime(&self.verge, &self.profiles) {
            Ok(v) => {
                *self.shared.order.write() = group_order(Some(&v));
                self.runtime = Some(v);
            }
            Err(e) => self.toast(true, format!("生成运行时配置失败: {e}")),
        }
        let _ = self.evt.send(Event::Init {
            verge: self.verge.clone(),
            profiles: self.profiles.clone(),
            runtime: self.runtime.clone(),
        });
        self.rebuild_streams();
        self.start_core().await;
    }

    fn rebuild_streams(&mut self) {
        for t in self.tasks.drain(..) {
            t.abort();
        }
        self.api = Self::build_api(&self.verge);
        *self.log_level.write() = self.verge.log_level.clone();
        let api = self.api.clone();
        let shared = self.shared.clone();
        let evt = self.evt.clone();
        // 轻量模式：仅保留代理轮询与日志，停掉流量/连接/规则流
        self.tasks.push(tasks::spawn_proxies_poll(api.clone(), shared, evt.clone()));
        if !self.verge.enable_lite_mode {
            self.tasks.push(tasks::spawn_traffic_ws(api.clone(), evt.clone()));
            self.tasks.push(tasks::spawn_connections_ws(api.clone(), evt.clone()));
            self.tasks.push(tasks::spawn_rules_poll(api.clone(), evt.clone()));
        }
        self.tasks.push(tasks::spawn_logs_stream(api, evt, self.log_level.clone()));
    }

    // ---------- 内核生命周期 ----------

    async fn start_core(&mut self) {
        if self.sup.running() || self.core_via_service {
            return;
        }
        let _ = self.evt.send(Event::CoreStatus(CoreStatus::Starting));
        self.core_want_run = true;
        self.restart_attempts = 0;

        // 服务模式（Windows）：内核经 cv-service 以 SYSTEM 运行，TUN 免应用提权
        #[cfg(windows)]
        if self.verge.enable_service_mode {
            match self.start_core_via_service() {
                Some(pid) => {
                    self.core_via_service = true;
                    let _ = self.evt.send(Event::CoreStatus(CoreStatus::Running(pid)));
                    self.post_start().await;
                    return;
                }
                None => {
                    self.toast(true, "服务模式不可用，回退到本地运行内核");
                }
            }
        }

        match self
            .sup
            .start(&dirs::app_dir(), &dirs::runtime_yaml(), self.core_log_tx.clone())
            .await
        {
            Ok(pid) => {
                let _ = self.evt.send(Event::CoreStatus(CoreStatus::Running(pid)));
                self.post_start().await;
            }
            Err(e) => {
                self.core_want_run = false;
                let _ = self.evt.send(Event::CoreStatus(CoreStatus::Failed(e.to_string())));
            }
        }
    }

    #[cfg(windows)]
    fn start_core_via_service(&self) -> Option<u32> {
        let client = cv_core::service::ServiceClient::connect().ok()?;
        if !client.alive() {
            return None;
        }
        let core = dirs::locate_core(self.verge.core_path.as_deref())?;
        let pid = client
            .start_core(
                &core.to_string_lossy(),
                &dirs::app_dir().to_string_lossy(),
                &dirs::runtime_yaml().to_string_lossy(),
            )
            .ok()?;
        Some(pid)
    }

    /// 服务是否已安装且存活
    #[cfg(windows)]
    fn service_alive(&self) -> bool {
        cv_core::service::ServiceClient::connect()
            .map(|c| c.alive())
            .unwrap_or(false)
    }

    /// 内核是否在运行（本地或经服务）
    fn core_running(&mut self) -> bool {
        #[cfg(windows)]
        if self.core_via_service {
            return true;
        }
        self.sup.running()
    }

    async fn post_start(&mut self) {
        // 等待 external-controller 就绪
        for _ in 0..20 {
            if let Ok(v) = self.api.version().await {
                let _ = self.evt.send(Event::CoreVersion(v.version));
                break;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        self.restore_selections().await;
        self.apply_sysproxy_state().await;
    }

    async fn restore_selections(&mut self) {
        let sels: Vec<ProfileSelected> = self
            .profiles
            .current_item()
            .and_then(|i| i.selected.clone())
            .unwrap_or_default();
        for s in sels {
            if let Some(now) = &s.now {
                let _ = self.api.select_proxy(&s.name, now).await;
            }
        }
    }

    async fn apply_sysproxy_state(&mut self) {
        if self.verge.enable_pac && self.core_running() {
            // PAC 模式优先于手动系统代理
            let res = cv_core::pac::write_pac_file(&self.verge).and_then(|url| {
                sysproxy::set_pac(&url).map_err(|e| anyhow::anyhow!("{e}"))
            });
            match res {
                Ok(()) => self.sysproxy_owned = true,
                Err(e) => self.toast(true, format!("设置 PAC 失败: {e}")),
            }
        } else if self.verge.enable_system_proxy {
            if self.core_running() {
                let bypass = self.verge.effective_bypass();
                if let Err(e) = sysproxy::set_sysproxy(self.verge.verge_mixed_port, &bypass) {
                    self.toast(true, format!("设置系统代理失败: {e}"));
                } else {
                    self.sysproxy_owned = true;
                }
            }
        } else if self.sysproxy_owned {
            // 只有本进程设置过才清除，避免误清其他代理软件（如原版 Clash Verge）的设置
            if let Err(e) = sysproxy::clear_sysproxy() {
                cv_core::log_error!("清除系统代理失败: {e}");
            }
            self.sysproxy_owned = false;
        }
    }

    async fn stop_core(&mut self) {
        self.core_want_run = false;
        #[cfg(windows)]
        if self.core_via_service {
            if let Ok(client) = cv_core::service::ServiceClient::connect() {
                let _ = client.stop_core();
            }
            self.core_via_service = false;
            let _ = self.evt.send(Event::CoreStatus(CoreStatus::Stopped));
            return;
        }
        let _ = self.sup.stop().await;
        let _ = self.evt.send(Event::CoreStatus(CoreStatus::Stopped));
    }

    async fn restart_core(&mut self) {
        self.stop_core().await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        self.start_core().await;
    }

    /// 重新生成 runtime 并决定 重启/热重载
    async fn sync_runtime(&mut self, force_restart: bool) {
        let old = self.runtime.clone();
        let new = match write_runtime(&self.verge, &self.profiles) {
            Ok(v) => v,
            Err(e) => {
                self.toast(true, format!("生成运行时配置失败: {e}"));
                return;
            }
        };
        *self.shared.order.write() = group_order(Some(&new));
        let changed = old.as_ref() != Some(&new);
        self.runtime = Some(new);
        if force_restart || listen_keys_changed(old.as_ref(), self.runtime.as_ref().unwrap()) {
            self.restart_core().await;
        } else if changed {
            self.reload_core().await;
        }
    }

    async fn reload_core(&mut self) {
        let path = dirs::runtime_yaml().to_string_lossy().to_string();
        match self.api.reload_configs(&path).await {
            Ok(_) => {
                self.restore_selections().await;
                if self.verge.auto_close_connection {
                    let _ = self.api.close_all_connections().await;
                }
            }
            Err(e) => {
                self.toast(true, format!("{e}"));
                self.restart_core().await;
            }
        }
    }

    // ---------- 设置应用 ----------

    async fn apply_verge(&mut self, new: Verge) {
        let old = self.verge.clone();
        self.verge = new;

        // TUN 需要管理员（服务模式下内核以 SYSTEM 运行，无需提权）
        #[cfg(windows)]
        if self.verge.enable_tun_mode && !sysproxy::is_admin() {
            let service_covers = self.verge.enable_service_mode && self.service_alive();
            if !service_covers {
                self.verge.enable_tun_mode = false;
                let _ = self.evt.send(Event::AskElevateTun);
            }
        }

        // 开机自启
        if old.enable_auto_launch != self.verge.enable_auto_launch {
            if let Err(e) = set_auto_launch(self.verge.enable_auto_launch) {
                self.toast(true, format!("设置开机自启失败: {e}"));
            }
        }

        // 系统代理 / PAC
        let bypass_changed = old.use_default_bypass != self.verge.use_default_bypass
            || old.system_proxy_bypass != self.verge.system_proxy_bypass;
        if old.enable_pac != self.verge.enable_pac
            || old.enable_system_proxy != self.verge.enable_system_proxy
            || bypass_changed
            || self.verge.enable_system_proxy && old.verge_mixed_port != self.verge.verge_mixed_port
        {
            self.apply_sysproxy_state().await;
        }

        // 日志级别
        *self.log_level.write() = self.verge.log_level.clone();

        // 轻量模式切换 → 重建轮询流
        if old.enable_lite_mode != self.verge.enable_lite_mode {
            self.rebuild_streams();
        }

        // 控制器/密钥变化 → 重建 API 客户端与流
        let ec_changed = old.external_controller_secret != self.verge.external_controller_secret
            || old.ec_addr() != self.verge.ec_addr();
        if ec_changed {
            self.rebuild_streams();
        }

        // 内核路径变化 / 服务模式切换 → 内核重启（重启路由会自动走服务或本地）
        let mut core_changed = false;
        #[cfg(windows)]
        if old.enable_service_mode != self.verge.enable_service_mode {
            core_changed = true;
        }
        if let Some(core) = dirs::locate_core(self.verge.core_path.as_deref()) {
            if self.sup.core_path() != Some(core.as_path()) {
                self.sup.set_core_path(core);
                core_changed = true;
            }
        }

        let mode_changed = old.clash_mode != self.verge.clash_mode;

        if let Err(e) = self.verge.save() {
            self.toast(true, format!("保存设置失败: {e}"));
        }
        self.push_verge();

        self.sync_runtime(core_changed || ec_changed).await;

        if mode_changed {
            let _ = self
                .api
                .patch_configs(serde_json::json!({ "mode": self.verge.clash_mode }));
        }
    }

    // ---------- 命令处理 ----------

    async fn handle(&mut self, cmd: Cmd) -> bool {
        match cmd {
            Cmd::Quit => return true,
            Cmd::ApplyVerge(v) => self.apply_verge(v).await,
            Cmd::RestartCore => self.restart_core().await,
            Cmd::SelectProfile(uid) => {
                if self.profiles.get(&uid).map(|i| i.is_profile()).unwrap_or(false) {
                    self.profiles.current = Some(uid);
                    let _ = self.profiles.save();
                    self.push_profiles();
                    self.sync_runtime(false).await;
                }
            }
            Cmd::ImportUrl { name, url, desc, user_agent, interval } => {
                self.import_url(name, url, desc, user_agent, interval).await;
            }
            Cmd::ImportFile { path, name } => {
                self.import_file(path, name);
            }
            Cmd::CreateLocal { name } => {
                self.create_local(name);
            }
            Cmd::CreateItem { kind, name, for_uid } => {
                self.create_item(kind, name, for_uid);
            }
            Cmd::UpdateProfile(uid) => {
                self.update_profile(&uid, true).await;
            }
            Cmd::UpdateAllProfiles => {
                self.update_all_profiles().await;
            }
            Cmd::ReactivateProfile => {
                self.sync_runtime(true).await;
                self.toast(false, "已重新激活当前订阅");
            }
            Cmd::DeleteProfile(uid) => {
                self.delete_profile(uid).await;
            }
            Cmd::RenameProfile { uid, name } => {
                if let Some(item) = self.profiles.get_mut(&uid) {
                    item.name = Some(name);
                    let _ = self.profiles.save();
                    self.push_profiles();
                }
            }
            Cmd::SetDesc { uid, desc } => {
                if let Some(item) = self.profiles.get_mut(&uid) {
                    item.desc = if desc.is_empty() { None } else { Some(desc) };
                    let _ = self.profiles.save();
                    self.push_profiles();
                }
            }
            Cmd::ReorderProfile { uid, up } => {
                self.reorder_profile(&uid, up);
            }
            Cmd::SetUpdateInterval { uid, minutes } => {
                if let Some(item) = self.profiles.get_mut(&uid) {
                    let opt = item.option.get_or_insert_with(ProfileOption::default);
                    opt.update_interval = if minutes > 0 { Some(minutes) } else { None };
                    let _ = self.profiles.save();
                    self.push_profiles();
                }
            }
            Cmd::SaveProfileFile { uid, content } => {
                let affects = self.save_profile_file(uid, content);
                if affects {
                    self.sync_runtime(false).await;
                }
            }
            Cmd::SelectProxy { group, name } => {
                self.select_proxy(group, name).await;
            }
            Cmd::TestGroupDelay(group) => {
                self.test_delay(group).await;
            }
            Cmd::TestSite { name, url } => {
                self.spawn_site_test(name, url);
            }
            Cmd::SaveDnsConfig { content } => {
                self.save_dns_config(content).await;
            }
            Cmd::CloseConnection(id) => {
                let _ = self.api.close_connection(&id).await;
            }
            Cmd::CloseAllConnections => {
                let _ = self.api.close_all_connections().await;
            }
            Cmd::CopyKernelFromInstalled => {
                self.copy_kernel().await;
            }
            Cmd::ImportFromInstalled => {
                self.import_from_installed().await;
            }
            Cmd::UwpLoopback => {
                #[cfg(windows)]
                {
                    let evt = self.evt.clone();
                    tokio::task::spawn_blocking(move || match cv_core::uwp::exempt_all_uwp() {
                        Ok((ok, total)) => evt.send(Event::Toast {
                            error: false,
                            msg: format!("UWP 回环解除完成：{ok}/{total} 个应用"),
                        }),
                        Err(e) => evt.send(Event::Toast { error: true, msg: format!("UWP 回环解除失败: {e}") }),
                    });
                }
                #[cfg(not(windows))]
                self.toast(false, "UWP 回环解除仅支持 Windows");
            }
            Cmd::BackupLocal { path } => {
                match cv_core::backup::backup_to(&path) {
                    Ok(()) => self.toast(false, format!("已备份到 {}", path.display())),
                    Err(e) => self.toast(true, format!("备份失败: {e}")),
                }
            }
            Cmd::RestoreLocal { path } => {
                self.restore_backup(&path).await;
            }
            Cmd::WebdavTest => {
                self.webdav_probe().await;
            }
            Cmd::WebdavBackup => {
                self.webdav_transfer(false).await;
            }
            Cmd::WebdavRestore => {
                self.webdav_transfer(true).await;
            }
            Cmd::CheckUpdate => {
                self.check_update().await;
            }
            Cmd::DoUpdate { url } => {
                self.download_update(url).await;
            }
            Cmd::InstallService => {
                self.install_service(false);
            }
            Cmd::UninstallService => {
                self.install_service(true);
            }
        }
        false
    }

    // ---------- 应用更新（GitHub Releases） ----------

    async fn check_update(&mut self) {
        let evt = self.evt.clone();
        tokio::spawn(async move {
            let current = format!("v{}", env!("CARGO_PKG_VERSION"));
            let (latest, notes, assets) = match fetch_latest_release().await {
                Ok(v) => v,
                Err(e) => {
                    let _ = evt.send(Event::Toast { error: true, msg: format!("检查更新失败: {e}") });
                    return;
                }
            };
            let newer = latest
                .as_ref()
                .map(|l| version_gt(l.trim_start_matches('v'), current.trim_start_matches('v')))
                .unwrap_or(false);
            let _ = evt.send(Event::UpdateInfo {
                current,
                latest: if newer { latest } else { None },
                notes,
                assets,
            });
        });
    }

    async fn download_update(&mut self, url: String) {
        let evt = self.evt.clone();
        self.toast(false, "开始下载更新…");
        tokio::spawn(async move {
            let res = download_and_install(&url).await;
            match res {
                Ok(installed) => {
                    if installed {
                        let _ = evt.send(Event::Toast { error: false, msg: "更新已启动，应用即将退出".into() });
                    } else {
                        let _ = cv_core::util::open_url(&url);
                        let _ = evt.send(Event::Toast { error: false, msg: "已打开发布页面，请手动下载安装".into() });
                    }
                }
                Err(e) => {
                    let _ = evt.send(Event::Toast { error: true, msg: format!("下载更新失败: {e}") });
                }
            }
        });
    }

    // ---------- 服务模式（Windows） ----------

    fn install_service(&mut self, uninstall: bool) {
        #[cfg(windows)]
        {
            let Some(svc_exe) = cv_core::service::locate_service_exe() else {
                self.toast(true, "未找到 cv-service.exe（需与应用同目录）");
                return;
            };
            let evt = self.evt.clone();
            let arg = if uninstall { "--uninstall" } else { "--install" };
            std::thread::spawn(move || {
                let ok = crate::elevate::run_elevated(&svc_exe.to_string_lossy(), &[arg]);
                if !ok {
                    let _ = evt.send(Event::Toast { error: true, msg: "未能以管理员运行服务安装程序".into() });
                    return;
                }
                std::thread::sleep(std::time::Duration::from_secs(3));
                let _ = evt.send(Event::ServiceChanged);
            });
        }
        #[cfg(not(windows))]
        {
            let _ = uninstall;
            self.toast(true, "服务模式仅支持 Windows");
        }
    }

    /// 从备份恢复：覆盖文件 → 重载配置 → 重建流 → 强制重启内核
    async fn restore_backup(&mut self, path: &std::path::Path) {
        if let Err(e) = cv_core::backup::restore_from(path) {
            self.toast(true, format!("恢复备份失败: {e}"));
            return;
        }
        self.verge = cv_core::model::Verge::load();
        self.profiles = cv_core::model::Profiles::load();
        self.push_verge();
        self.push_profiles();
        self.apply_sysproxy_state().await;
        self.rebuild_streams();
        self.sync_runtime(true).await;
        self.toast(false, "备份已恢复");
    }

    fn webdav_ctx(&self) -> anyhow::Result<(reqwest::Client, String, Option<(String, String)>)> {
        let url = self.verge.webdav_url.trim_end_matches('/').to_string();
        if url.is_empty() {
            anyhow::bail!("未配置 WebDAV 地址");
        }
        let auth = if self.verge.webdav_username.is_empty() {
            None
        } else {
            Some((self.verge.webdav_username.clone(), self.verge.webdav_password.clone()))
        };
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(60))
            .build()?;
        Ok((client, url, auth))
    }

    fn webdav_auth(req: reqwest::RequestBuilder, auth: &Option<(String, String)>) -> reqwest::RequestBuilder {
        match auth {
            Some((u, p)) => req.basic_auth(u, Some(p)),
            None => req,
        }
    }

    async fn webdav_probe(&mut self) {
        let ctx = match self.webdav_ctx() {
            Ok(c) => c,
            Err(e) => return self.toast(true, format!("WebDAV 测试失败: {e}")),
        };
        let (client, base, auth) = &ctx;
        let probe = format!("{base}/clash-verge-cust-probe.txt");
        let out: anyhow::Result<String> = async {
            let resp = Self::webdav_auth(client.put(&probe), auth).body("probe").send().await?;
            let status = resp.status();
            if status.is_success() || status.as_u16() == 201 || status.as_u16() == 204 {
                let _ = Self::webdav_auth(client.delete(&probe), auth).send().await;
                Ok("WebDAV 连接正常".to_string())
            } else {
                Ok(format!("WebDAV 响应异常: HTTP {status}"))
            }
        }
        .await;
        match out {
            Ok(msg) => self.toast(false, msg),
            Err(e) => self.toast(true, format!("WebDAV 测试失败: {e}")),
        }
    }

    /// WebDAV 上传/下载备份（zip）
    async fn webdav_transfer(&mut self, restore: bool) {
        let ctx = match self.webdav_ctx() {
            Ok(c) => c,
            Err(e) => return self.toast(true, format!("WebDAV 备份失败: {e}")),
        };
        let (client, base, auth) = &ctx;
        let tmp = cv_core::dirs::app_dir().join("clash-verge-cust-backup.zip");
        let remote = format!("{base}/clash-verge-cust-backup.zip");
        let out: anyhow::Result<()> = if restore {
            async {
                let resp = Self::webdav_auth(client.get(&remote), auth).send().await?;
                let status = resp.status();
                if !status.is_success() {
                    anyhow::bail!("下载失败: HTTP {status}");
                }
                let bytes = resp.bytes().await?;
                std::fs::write(&tmp, &bytes)?;
                cv_core::backup::restore_from(&tmp)?;
                let _ = std::fs::remove_file(&tmp);
                Ok(())
            }
            .await
        } else {
            async {
                cv_core::backup::backup_to(&tmp)?;
                let data = std::fs::read(&tmp)?;
                let resp = Self::webdav_auth(client.put(&remote), auth).body(data).send().await?;
                let _ = std::fs::remove_file(&tmp);
                let status = resp.status();
                if !(status.is_success() || status.as_u16() == 201 || status.as_u16() == 204) {
                    anyhow::bail!("上传失败: HTTP {status}");
                }
                Ok(())
            }
            .await
        };
        match out {
            Ok(()) => {
                if restore {
                    self.verge = cv_core::model::Verge::load();
                    self.profiles = cv_core::model::Profiles::load();
                    self.push_verge();
                    self.push_profiles();
                    self.apply_sysproxy_state().await;
                    self.rebuild_streams();
                    self.sync_runtime(true).await;
                    self.toast(false, "已从 WebDAV 恢复备份");
                } else {
                    self.toast(false, "备份已上传到 WebDAV");
                }
            }
            Err(e) => self.toast(true, format!("WebDAV 备份失败: {e}")),
        }
    }

    async fn select_proxy(&mut self, group: String, name: String) {
        if let Err(e) = self.api.select_proxy(&group, &name).await {
            self.toast(true, format!("{e}"));
            return;
        }
        // 记录到当前订阅 selected
        if let Some(item) = self.profiles.current_item_mut() {
            let selected = item.selected.get_or_insert_with(Vec::new);
            match selected.iter_mut().find(|s| s.name == group) {
                Some(s) => s.now = Some(name.clone()),
                None => selected.push(ProfileSelected { name: group.clone(), now: Some(name.clone()) }),
            }
            let _ = self.profiles.save();
            let _ = self.evt.send(Event::ProfilesChanged(self.profiles.clone()));
        }
        if let Some(p) = self.shared.proxies.write().get_mut(&group) {
            p.now = Some(name);
        }
        self.push_proxies_snapshot();
        if self.verge.auto_close_connection {
            let _ = self.api.close_all_connections().await;
        }
    }

    async fn test_delay(&mut self, group: Option<String>) {
        let groups: Vec<String> = match &group {
            Some(g) => vec![g.clone()],
            None => self.shared.order.read().clone(),
        };
        if groups.is_empty() {
            return;
        }
        let api = self.api.clone();
        let shared = self.shared.clone();
        let evt = self.evt.clone();
        let url = self.verge.default_latency_test.clone();
        let timeout = self.verge.default_latency_timeout;
        let _ = self.evt.send(Event::DelayTesting { group: group.clone(), running: true });
        tokio::spawn(async move {
            use futures_util::StreamExt;
            for g in &groups {
                let members: Vec<String> = shared
                    .proxies
                    .read()
                    .get(g)
                    .map(|p| p.all.clone())
                    .unwrap_or_default();
                if members.is_empty() {
                    continue;
                }
                let _ = evt.send(Event::DelayTesting { group: Some(g.clone()), running: true });
                let mut results: Vec<(String, Option<u32>)> = Vec::new();
                let mut stream = futures_util::stream::iter(members)
                    .map(|m| {
                        let api = api.clone();
                        let url = url.clone();
                        async move {
                            let d = api.delay(&m, &url, timeout).await.ok();
                            (m, d)
                        }
                    })
                    .buffer_unordered(8);
                while let Some((name, delay)) = stream.next().await {
                    {
                        let mut proxies = shared.proxies.write();
                        if let Some(p) = proxies.get_mut(&name) {
                            p.history.push(DelayHistory { time: None, delay: delay.unwrap_or(0) });
                            if p.history.len() > 5 {
                                let drop_n = p.history.len() - 5;
                                p.history.drain(..drop_n);
                            }
                        }
                    }
                    results.push((name, delay));
                    let proxies = shared.proxies.read().clone();
                    let order = shared.order.read().clone();
                    let _ = evt.send(Event::ProxiesSnapshot { order, proxies });
                }
                let _ = evt.send(Event::DelayTesting { group: Some(g.clone()), running: false });
            }
            let _ = evt.send(Event::DelayTesting { group, running: false });
        });
    }

    // ---------- 订阅管理 ----------

    fn make_room_for(&self, uid: &str) -> PathBuf {
        dirs::profiles_dir().join(format!("{uid}.yaml"))
    }

    fn ensure_current(&mut self, uid: &str) {
        if self.profiles.current.is_none() {
            self.profiles.current = Some(uid.to_string());
        }
    }

    async fn fetch_profile(
        &self,
        url: &str,
        user_agent: Option<&str>,
        with_proxy: bool,
        self_proxy: bool,
    ) -> anyhow::Result<FetchedProfile> {
        let mut builder = reqwest::Client::builder()
            .user_agent(user_agent.unwrap_or("clash-verge/v2.6.0"))
            .timeout(Duration::from_secs(30));
        if self_proxy {
            builder = builder.proxy(reqwest::Proxy::all(format!(
                "http://127.0.0.1:{}",
                self.verge.verge_mixed_port
            ))?);
        } else if !with_proxy {
            builder = builder.no_proxy();
        }
        let client = builder.build()?;
        let resp = client.get(url).send().await?.error_for_status()?;
        let headers = resp.headers().clone();
        let sub = headers
            .get("subscription-userinfo")
            .and_then(|v| v.to_str().ok())
            .map(util::parse_subinfo);
        let interval_min = headers
            .get("profile-update-interval")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<i64>().ok());
        let home = headers
            .get("profile-web-page-url")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());
        let text = resp.text().await?;
        Ok(FetchedProfile { text, sub, interval_min, home })
    }

    fn valid_profile_yaml(text: &str) -> bool {
        matches!(serde_yaml::from_str::<Value>(text), Ok(Value::Mapping(_)))
    }

    async fn import_url(
        &mut self,
        name: String,
        url: String,
        desc: Option<String>,
        user_agent: Option<String>,
        interval: Option<i64>,
    ) {
        match self.fetch_profile(&url, user_agent.as_deref(), false, false).await {
            Ok(f) => {
                if !Self::valid_profile_yaml(&f.text) {
                    self.toast(true, "订阅内容不是有效的 Clash 配置（YAML 映射）");
                    return;
                }
                let uid = util::gen_uid();
                let path = self.make_room_for(&uid);
                if let Err(e) = std::fs::write(&path, &f.text) {
                    self.toast(true, format!("写入订阅文件失败: {e}"));
                    return;
                }
                let item = ProfileItem {
                    uid: uid.clone(),
                    typ: "remote".into(),
                    name: if name.is_empty() { None } else { Some(name) },
                    desc: desc.filter(|d| !d.is_empty()),
                    file: Some(format!("{uid}.yaml")),
                    url: Some(url),
                    home: f.home,
                    updated: Some(util::now_ts()),
                    extra: f.sub.map(sub_info_to_extra),
                    option: Some(ProfileOption {
                        update_interval: interval.or(f.interval_min),
                        user_agent,
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                let is_first = self.profiles.items.iter().all(|i| !i.is_profile());
                self.profiles.push(item);
                if is_first {
                    self.profiles.current = Some(uid.clone());
                }
                self.ensure_current(&uid);
                let _ = self.profiles.save();
                self.push_profiles();
                self.toast(false, "订阅导入成功");
                if self.profiles.current.as_deref() == Some(uid.as_str()) {
                    self.sync_runtime(false).await;
                }
            }
            Err(e) => self.toast(true, format!("下载订阅失败: {e}")),
        }
    }

    fn import_file(&mut self, path: PathBuf, name: Option<String>) {
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                if !Self::valid_profile_yaml(&text) {
                    self.toast(true, "文件不是有效的 Clash 配置（YAML 映射）");
                    return;
                }
                let uid = util::gen_uid();
                let dst = self.make_room_for(&uid);
                if let Err(e) = std::fs::write(&dst, &text) {
                    self.toast(true, format!("写入订阅文件失败: {e}"));
                    return;
                }
                let display = name.or_else(|| {
                    path.file_stem().map(|s| s.to_string_lossy().to_string())
                });
                let item = ProfileItem {
                    uid: uid.clone(),
                    typ: "local".into(),
                    name: display,
                    file: Some(format!("{uid}.yaml")),
                    updated: Some(util::now_ts()),
                    ..Default::default()
                };
                let is_first = self.profiles.items.iter().all(|i| !i.is_profile());
                self.profiles.push(item);
                if is_first {
                    self.profiles.current = Some(uid);
                }
                let _ = self.profiles.save();
                self.push_profiles();
                self.toast(false, "配置导入成功");
            }
            Err(e) => self.toast(true, format!("读取文件失败: {e}")),
        }
    }

    fn create_local(&mut self, name: String) {
        let uid = util::gen_uid();
        let tpl = "# 本地配置\nmixed-port: 7897\nproxies: []\nrules:\n  - MATCH,DIRECT\n";
        let path = self.make_room_for(&uid);
        if let Err(e) = std::fs::write(&path, tpl) {
            self.toast(true, format!("创建配置失败: {e}"));
            return;
        }
        self.profiles.push(ProfileItem {
            uid: uid.clone(),
            typ: "local".into(),
            name: if name.is_empty() { None } else { Some(name) },
            file: Some(format!("{uid}.yaml")),
            updated: Some(util::now_ts()),
            ..Default::default()
        });
        let is_first = self.profiles.items.len() == 1;
        if is_first {
            self.profiles.current = Some(uid);
        }
        let _ = self.profiles.save();
        self.push_profiles();
    }

    async fn update_profile(&mut self, uid: &str, notify: bool) {
        let Some(item) = self.profiles.get(uid).cloned() else { return };
        let Some(url) = item.url.clone() else {
            if notify { self.toast(false, "本地配置无需更新"); }
            return;
        };
        let opt = item.option.clone().unwrap_or_default();
        let fetched = self
            .fetch_profile(
                &url,
                opt.user_agent.as_deref(),
                opt.with_proxy.unwrap_or(false),
                opt.self_proxy.unwrap_or(false),
            )
            .await;
        match fetched {
            Ok(f) => {
                if !Self::valid_profile_yaml(&f.text) {
                    if notify { self.toast(true, "订阅更新内容无效"); }
                    return;
                }
                let Some(path) = item.file_path() else { return };
                if let Err(e) = std::fs::write(&path, &f.text) {
                    if notify { self.toast(true, format!("写入订阅文件失败: {e}")); }
                    return;
                }
                let now = util::now_ts();
                if let Some(it) = self.profiles.get_mut(uid) {
                    it.updated = Some(now);
                    if let Some(s) = f.sub {
                        it.extra = Some(sub_info_to_extra(s));
                    }
                    if let Some(h) = f.home {
                        it.home = Some(h);
                    }
                }
                let _ = self.profiles.save();
                self.push_profiles();
                if notify {
                    self.toast(false, "订阅更新成功");
                }
                if self.profiles.current.as_deref() == Some(uid) {
                    self.sync_runtime(false).await;
                }
            }
            Err(e) => {
                if notify {
                    self.toast(true, format!("更新订阅失败: {e}"));
                }
            }
        }
    }

    async fn update_all_profiles(&mut self) {
        let uids: Vec<String> = self
            .profiles
            .items
            .iter()
            .filter(|i| i.typ == "remote" && i.url.is_some())
            .map(|i| i.uid.clone())
            .collect();
        for uid in &uids {
            self.update_profile(uid, false).await;
        }
        self.toast(false, format!("已更新 {} 个订阅", uids.len()));
    }

    fn create_item(&mut self, kind: String, name: String, for_uid: Option<String>) {
        // 全局 merge/script 用固定 uid；伴生条目与 rules/proxies/groups 用随机 uid
        let global_uid = match kind.as_str() {
            "merge" => Some("Merge".to_string()),
            "script" => Some("Script".to_string()),
            _ => None,
        };
        let uid = match (&for_uid, global_uid) {
            (None, Some(g)) => g,
            _ => util::gen_uid(),
        };
        let label = match kind.as_str() {
            "script" => "脚本",
            "merge" => "扩展配置",
            "rules" => "伴生规则",
            "proxies" => "伴生节点",
            "groups" => "伴生代理组",
            _ => return,
        };
        if self.profiles.get(&uid).is_some() {
            self.toast(false, format!("{label}已存在"));
            return;
        }
        let ext = if kind == "script" { "js" } else { "yaml" };
        let file = format!("{uid}.{ext}");
        let path = dirs::profiles_dir().join(&file);
        let tpl = match kind.as_str() {
            "script" => cv_core::script::ITEM_SCRIPT.to_string(),
            "merge" => "# 扩展配置（Merge）\n# 支持 override: 覆盖任意字段；prepend-rules / append-rules：\n#   前插/追加规则；prepend-proxies / append-proxies；\n#   prepend-proxy-groups / append-proxy-groups\n\noverride:\n  # mixed-port: 7897\n".to_string(),
            "rules" => "# 伴生规则：prepend 前插 / append 追加（作用于当前订阅的 rules 列表）\nprepend:\n  - DOMAIN-SUFFIX,example.com,DIRECT\nappend: []\n".to_string(),
            "proxies" => "# 伴生节点：prepend 前插 / append 追加（作用于当前订阅的 proxies 列表）\nprepend: []\nappend: []\n".to_string(),
            "groups" => "# 伴生代理组：prepend 前插 / append 追加（作用于当前订阅的 proxy-groups 列表）\nprepend: []\nappend: []\n".to_string(),
            _ => return,
        };
        if let Err(e) = std::fs::write(&path, tpl) {
            self.toast(true, format!("创建文件失败: {e}"));
            return;
        }
        let item = ProfileItem {
            uid: uid.clone(),
            typ: kind.clone(),
            name: if name.is_empty() { None } else { Some(name) },
            file: Some(file),
            updated: Some(util::now_ts()),
            ..Default::default()
        };
        if let Some(f) = &for_uid {
            if let Some(it) = self.profiles.get_mut(f) {
                let opt = it.option.get_or_insert_with(Default::default);
                match kind.as_str() {
                    "script" => opt.script = Some(uid.clone()),
                    "merge" => opt.merge = Some(uid.clone()),
                    "rules" => opt.rules = Some(uid.clone()),
                    "proxies" => opt.proxies = Some(uid.clone()),
                    "groups" => opt.groups = Some(uid.clone()),
                    _ => {}
                }
            }
        }
        self.profiles.push(item);
        let _ = self.profiles.save();
        self.push_profiles();
        self.toast(false, format!("{label}已创建"));
    }

    fn reorder_profile(&mut self, uid: &str, up: bool) {
        let Some(pos) = self.profiles.items.iter().position(|i| i.uid == uid) else { return };
        let len = self.profiles.items.len();
        let target = if up {
            pos.checked_sub(1)
        } else if pos + 1 < len {
            Some(pos + 1)
        } else {
            None
        };
        if let Some(t) = target {
            self.profiles.items.swap(pos, t);
            let _ = self.profiles.save();
            self.push_profiles();
        }
    }

    fn spawn_site_test(&self, name: String, url: String) {
        let evt = self.evt.clone();
        let port = self.verge.verge_mixed_port;
        tokio::spawn(async move {
            let mut builder = reqwest::Client::builder().timeout(Duration::from_secs(10));
            if let Ok(p) = reqwest::Proxy::all(format!("http://127.0.0.1:{port}")) {
                builder = builder.proxy(p);
            }
            let Ok(client) = builder.build() else { return };
            let t0 = std::time::Instant::now();
            let res = client.get(&url).send().await;
            let evt = &evt;
            match res {
                Ok(_) => {
                    let _ = evt.send(Event::SiteTest { name, ok: true, ms: t0.elapsed().as_millis() as u32, err: None });
                }
                Err(e) => {
                    let _ = evt.send(Event::SiteTest { name, ok: false, ms: 0, err: Some(e.to_string()) });
                }
            }
        });
    }

    async fn save_dns_config(&mut self, content: String) {
        if let Err(e) = std::fs::write(dirs::dns_config_yaml(), &content) {
            self.toast(true, format!("写入 DNS 配置失败: {e}"));
            return;
        }
        if self.verge.enable_dns_settings {
            self.sync_runtime(false).await;
        }
        self.toast(false, "DNS 覆盖配置已保存");
    }

    async fn delete_profile(&mut self, uid: String) {
        let Some(item) = self.profiles.get(&uid).cloned() else { return };
        if !item.is_profile() {
            return;
        }
        if let Some(path) = item.file_path() {
            let _ = std::fs::remove_file(path);
        }
        self.profiles.items.retain(|i| i.uid != uid);
        if self.profiles.current.as_deref() == Some(uid.as_str()) {
            self.profiles.current = self
                .profiles
                .items
                .iter()
                .find(|i| i.is_profile())
                .map(|i| i.uid.clone());
        }
        let _ = self.profiles.save();
        self.push_profiles();
        self.sync_runtime(false).await; // 立即生效（current 可能变化）
    }

    fn save_profile_file(&mut self, uid: String, content: String) -> bool {
        if !Self::valid_profile_yaml(&content) {
            self.toast(true, "内容不是有效的 YAML 映射，未保存");
            return false;
        }
        let Some(item) = self.profiles.get(&uid).cloned() else { return false };
        let Some(path) = item.file_path() else { return false };
        if let Err(e) = std::fs::write(&path, &content) {
            self.toast(true, format!("保存失败: {e}"));
            return false;
        }
        if let Some(it) = self.profiles.get_mut(&uid) {
            it.updated = Some(util::now_ts());
        }
        let _ = self.profiles.save();
        self.push_profiles();
        self.toast(false, "已保存");
        // 是否影响当前运行配置
        uid == "Merge"
            || self.profiles.current.as_deref() == Some(uid.as_str())
            || self
                .profiles
                .current_item()
                .and_then(|i| i.option.as_ref().and_then(|o| o.merge.clone()))
                .as_deref()
                == Some(uid.as_str())
    }

    async fn copy_kernel(&mut self) {
        self.toast(false, "正在复制内核与 geo 资源…");
        let res = tokio::task::spawn_blocking(dirs::copy_installed_core).await;
        match res {
            Ok(Ok(path)) => {
                self.verge.core_path = Some(path.to_string_lossy().to_string());
                let _ = self.verge.save();
                self.sup.set_core_path(path);
                self.push_verge();
                self.toast(false, "内核复制完成，重启内核中");
                self.restart_core().await;
            }
            Ok(Err(e)) => self.toast(true, format!("{e}")),
            Err(e) => self.toast(true, format!("复制任务失败: {e}")),
        }
    }

    async fn import_from_installed(&mut self) {
        let verge = self.verge.clone();
        let res = tokio::task::spawn_blocking(move || import_installed(verge)).await;
        match res {
            Ok(Ok((verge, profiles, summary))) => {
                let had_current_changed = profiles.current.is_some();
                self.verge = verge;
                self.profiles = profiles;
                let _ = self.verge.save();
                let _ = self.profiles.save();
                self.push_verge();
                self.push_profiles();
                self.toast(false, summary);
                if had_current_changed {
                    self.sync_runtime(true).await;
                }
            }
            Ok(Err(e)) => self.toast(true, format!("{e}")),
            Err(e) => self.toast(true, format!("导入任务失败: {e}")),
        }
    }

    // ---------- 周期任务 ----------

    async fn on_tick(&mut self) {
        // 内核健康检查 + 意外退出自动重启
        if self.core_want_run && !self.core_running() {
            if self.restart_attempts < 5 {
                self.restart_attempts += 1;
                cv_core::log_error!("内核意外退出，第 {} 次自动重启", self.restart_attempts);
                let _ = self.evt.send(Event::CoreStatus(CoreStatus::Failed("内核意外退出，正在重启".into())));
                self.restart_core().await;
            } else {
                self.core_want_run = false;
                let _ = self.evt.send(Event::CoreStatus(CoreStatus::Failed("内核多次退出，已停止自动重启".into())));
            }
            return;
        }
        // 订阅自动更新
        let now = util::now_ts();
        let mut due: Option<String> = None;
        for item in &self.profiles.items {
            if item.typ != "remote" || item.url.is_none() {
                continue;
            }
            let opt = match &item.option {
                Some(o) => o,
                None => continue,
            };
            let allow = opt.allow_auto_update.unwrap_or(true);
            let interval = opt.update_interval.unwrap_or(0);
            if !allow || interval <= 0 {
                continue;
            }
            let updated = item.updated.unwrap_or(0);
            if now - updated >= interval * 60 {
                due = Some(item.uid.clone());
                break;
            }
        }
        if let Some(uid) = due {
            cv_core::log_info!("订阅 {} 到期，自动更新", uid);
            self.update_profile(&uid, false).await;
        }
        // 系统代理守护
        #[cfg(windows)]
        if self.verge.enable_system_proxy && self.verge.enable_proxy_guard && self.core_running() {
            let expected_server = format!("127.0.0.1:{}", self.verge.verge_mixed_port);
            let expected_bypass = self.verge.effective_bypass();
            let ok = match sysproxy::get_sysproxy() {
                Some((server, bypass)) => server == expected_server && bypass == expected_bypass,
                None => false,
            };
            if !ok {
                cv_core::log_info!("系统代理被外部修改，自动恢复");
                let _ = sysproxy::set_sysproxy(self.verge.verge_mixed_port, &expected_bypass);
            }
        }
    }

    async fn shutdown(&mut self) {
        if self.sysproxy_owned {
            // 退出时释放自己设置的系统代理；非所有者不动注册表
            let _ = sysproxy::clear_sysproxy();
            self.sysproxy_owned = false;
        }
        if self.sup.running() || self.core_via_service {
            self.stop_core().await;
        }
        for t in self.tasks.drain(..) {
            t.abort();
        }
    }
}

struct FetchedProfile {
    text: String,
    sub: Option<util::SubInfo>,
    interval_min: Option<i64>,
    home: Option<String>,
}

fn sub_info_to_extra(s: util::SubInfo) -> cv_core::model::ProfileExtra {
    cv_core::model::ProfileExtra {
        upload: s.upload,
        download: s.download,
        total: s.total,
        expire: s.expire,
    }
}

fn set_auto_launch(enable: bool) -> anyhow::Result<()> {
    let exe = std::env::current_exe()?.to_string_lossy().to_string();
    let al = auto_launch::AutoLaunchBuilder::new()
        .set_app_name("clash-verge-cust")
        .set_app_path(&exe)
        .build()?;
    if enable {
        if !al.is_enabled()? {
            al.enable()?;
        }
    } else if al.is_enabled()? {
        al.disable()?;
    }
    Ok(())
}

/// 从已安装的 Clash Verge 导入订阅与设置
fn import_installed(mut verge: Verge) -> anyhow::Result<(Verge, Profiles, String)> {
    let src = dirs::installed_verge_appdata()
        .ok_or_else(|| anyhow::anyhow!("未找到已安装 Clash Verge 的用户数据目录"))?;
    let text = std::fs::read_to_string(src.join("profiles.yaml"))?;
    let src_profiles: Profiles = serde_yaml::from_str(&text)?;
    let dst = dirs::profiles_dir();

    let mut out = Profiles::default();
    let mut count = 0usize;

    // 全局 Merge
    if let Some(m) = src_profiles.get("Merge") {
        if let Some(f) = &m.file {
            let p = src.join("profiles").join(f);
            if p.is_file() {
                let _ = std::fs::copy(&p, dst.join(f));
                out.push(ProfileItem {
                    uid: "Merge".into(),
                    typ: "merge".into(),
                    file: Some(f.clone()),
                    ..Default::default()
                });
            }
        }
    }
    // merge 条目（订阅专属）
    for item in &src_profiles.items {
        if item.typ == "merge" && item.uid != "Merge" {
            if let Some(f) = &item.file {
                let p = src.join("profiles").join(f);
                if p.is_file() {
                    let _ = std::fs::copy(&p, dst.join(f));
                    out.push(ProfileItem {
                        uid: item.uid.clone(),
                        typ: "merge".into(),
                        file: Some(f.clone()),
                        ..Default::default()
                    });
                }
            }
        }
    }
    // remote / local 订阅
    for item in &src_profiles.items {
        if !item.is_profile() {
            continue;
        }
        let Some(f) = &item.file else { continue };
        let p = src.join("profiles").join(f);
        if !p.is_file() {
            continue;
        }
        let _ = std::fs::copy(&p, dst.join(f));
        let mut opt = item.option.clone().unwrap_or_default();
        // merge 引用保留（仅当导入成功）
        if let Some(muid) = opt.merge.clone() {
            if out.get(&muid).is_none() {
                opt.merge = None;
            }
        }
        out.push(ProfileItem {
            uid: item.uid.clone(),
            typ: item.typ.clone(),
            name: item.name.clone(),
            file: Some(f.clone()),
            url: item.url.clone(),
            home: item.home.clone(),
            updated: item.updated,
            selected: item.selected.clone(),
            extra: item.extra.clone(),
            option: Some(opt),
            ..Default::default()
        });
        count += 1;
    }
    out.current = src_profiles.current.clone().filter(|c| out.get(c).is_some());

    // 采用已安装版本的关键设置
    if let Ok(v) = std::fs::read_to_string(src.join("verge.yaml")) {
        if let Ok(Value::Mapping(m)) = serde_yaml::from_str::<Value>(&v) {
            let get = |k: &str| m.get(&Value::String(k.into())).cloned();
            if let Some(Value::Number(n)) = get("verge_mixed_port") {
                if let Some(p) = n.as_u64() { verge.verge_mixed_port = p as u16; }
            }
            if let Some(Value::Number(n)) = get("verge_socks_port") {
                if let Some(p) = n.as_u64() { verge.verge_socks_port = p as u16; }
            }
            if let Some(Value::Number(n)) = get("verge_port") {
                if let Some(p) = n.as_u64() { verge.verge_port = p as u16; }
            }
            if let Some(Value::Bool(b)) = get("verge_socks_enabled") { verge.verge_socks_enabled = b; }
            if let Some(Value::Bool(b)) = get("verge_http_enabled") { verge.verge_http_enabled = b; }
            // 不搬 enable_system_proxy：与原版共用一台机器时，接管系统代理但入站端口被原版占用会断网。
            // 保持默认关闭，用户确认要接管时再手动开启。
            if let Some(Value::Bool(_)) = get("enable_system_proxy") { verge.enable_system_proxy = false; }
            if let Some(Value::Bool(b)) = get("use_default_bypass") { verge.use_default_bypass = b; }
            if let Some(Value::String(s)) = get("system_proxy_bypass") { verge.system_proxy_bypass = s; }
            if let Some(Value::String(s)) = get("language") { verge.language = s; }
        }
    }
    // 内核与 geo 资源
    if dirs::locate_core(verge.core_path.as_deref()).is_none() {
        let _ = dirs::copy_installed_core();
    }

    let summary = format!("从已安装 Clash Verge 导入 {count} 个订阅配置");
    Ok((verge, out, summary))
}

// ---------- 应用更新辅助（GitHub Releases） ----------

const UPDATE_REPO: &str = "https://api.github.com/repos/zxxiao2012/clash-verge-cust/releases/latest";

fn version_gt(a: &str, b: &str) -> bool {
    let pa: Vec<u64> = a.split('.').map(|s| s.trim().parse().unwrap_or(0)).collect();
    let pb: Vec<u64> = b.split('.').map(|s| s.trim().parse().unwrap_or(0)).collect();
    for i in 0..pa.len().max(pb.len()) {
        let x = pa.get(i).copied().unwrap_or(0);
        let y = pb.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

async fn fetch_latest_release() -> anyhow::Result<(Option<String>, String, Vec<(String, String)>)> {
    let client = reqwest::Client::builder()
        .user_agent("clash-verge-cust")
        .no_proxy()
        .timeout(Duration::from_secs(15))
        .build()?;
    let resp: serde_json::Value = client.get(UPDATE_REPO).send().await?.error_for_status()?.json().await?;
    let tag = resp["tag_name"].as_str().map(str::to_string);
    let notes = resp["body"].as_str().unwrap_or_default().chars().take(2000).collect::<String>();
    let mut assets = Vec::new();
    if let Some(arr) = resp["assets"].as_array() {
        for a in arr {
            if let (Some(n), Some(u)) = (a["name"].as_str(), a["browser_download_url"].as_str()) {
                assets.push((n.to_string(), u.to_string()));
            }
        }
    }
    Ok((tag, notes, assets))
}

/// 下载更新并安装；返回 true = 已自动安装（应用应退出）
async fn download_and_install(url: &str) -> anyhow::Result<bool> {
    #[cfg(windows)]
    if url.ends_with(".exe") {
        let client = reqwest::Client::builder()
            .user_agent("clash-verge-cust")
            .timeout(Duration::from_secs(600))
            .build()?;
        let bytes = client.get(url).send().await?.error_for_status()?.bytes().await?;
        let path = std::env::temp_dir().join("clash-verge-cust-setup.exe");
        std::fs::write(&path, &bytes)?;
        use std::os::windows::process::CommandExt;
        std::process::Command::new(&path)
            .arg("/S")
            .creation_flags(0x0800_0000)
            .spawn()?;
        // 给安装器留出接管时间
        tokio::time::sleep(Duration::from_secs(2)).await;
        return Ok(true);
    }
    let _ = cv_core::util::open_url(url);
    Ok(false)
}
