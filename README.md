# Clash Verge Cust

Clash Verge Rev（对齐 **v2.6.1**）的 **纯 Rust 复刻版** —— 用 Rust（egui GUI + tokio 后台）重新实现桌面客户端，调用 mihomo 内核（`verge-mihomo`）处理实际代理流量。不依赖 Node.js / WebView / Tauri，跨 Windows / macOS / Linux。

## 功能

### 订阅
- URL 导入（描述/自定义 UA/更新间隔）、本地文件导入、手动更新、更新全部、自动定时更新（下限 24h，对齐原版）
- 订阅流量/到期信息（`subscription-userinfo` 响应头）、`Profile-Web-Page-Url` 主页、`Profile-Update-Interval` 间隔
- 内置编辑器（YAML / JavaScript）、重新激活（重新生成运行时配置并重启内核）、上下移排序
- **Script 脚本增强链**（boa_engine 纯 Rust JS 引擎）：`function main(config, profileName)` + `console.*` 日志收集，与原版兼容
- 扩展配置（Merge）：`prepend/append-rules/-proxies/-proxy-groups` + `override`，支持全局与订阅级、伴生条目

### 代理 / 规则 / 连接 / 日志
- 代理组网格（列数可配）、Selector 手动切换、组测速/全局测速、延迟排序、协议细节、模式切换（规则/全局/直连）
- 延迟分级配色（<250 绿 / <400 蓝 / ≥400 橙 / 超时红）
- 规则页（/rules 实时）、连接页（搜索/网络过滤/速度排序/单条详情与断开/全部断开，上下行实时速率）
- 日志页：内核 + mihomo 双源、级别过滤、搜索、暂停、升降序、自动滚动

### 系统集成
- **系统代理**：Windows 注册表 + WinINet 刷新；macOS networksetup；Linux gsettings；绕过列表可编辑、代理守护（防篡改）
- **TUN 模式**：mixed/gvisor/system 栈，需管理员/root（一键提权重启 `--elevated --enable-tun`）
- **托盘**：模式切换、配置切换、代理子菜单（组→节点）、系统代理/TUN 开关、打开目录（配置/内核/日志）、重启内核/应用、图标状态变色
- 单实例（Windows 互斥体 / Unix flock）、关闭到托盘、开机自启、静默启动、暗/亮主题（对齐原版配色）、中文字体回退
- 网络连通性测试页（经当前代理节点访问常用站点）

### 内核与迁移
- 自动定位已安装内核（Windows: `C:\Program Files\Clash Verge`；macOS: `/Applications/Clash Verge.app`）、一键复制
- Job Object（Windows）/进程组（Unix）保证强杀 GUI 时内核随之退出、不产生孤儿
- **从已安装版迁移**：一键导入原版订阅、全局 Merge/Script、端口/绕过等设置
- 运行时配置生成：订阅 → 伴生 → 全局 Merge → 订阅 merge → Script 链 → 端口/模式/TUN/EC/CORS/DNS 覆盖 → `runtime.yaml`（hysteria2 alpn 小写等内置增强）

## 构建与运行

```bash
cargo build --release
# Windows: target\release\clash-verge-cust.exe
```

Linux 需先安装 GTK 构建依赖：

```bash
sudo apt install libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev
```

- 数据目录：Windows `%APPDATA%\clash-verge-cust`；macOS `~/Library/Application Support/clash-verge-cust`；Linux `~/.config/clash-verge-cust`
- 内核查找顺序：设置中显式路径 → 数据目录 → 已安装的 Clash Verge → PATH

### 生成图标资源（提交于 `assets/`）

```bash
cargo run -p cv-app --example gen-icon -- assets   # icon.png + icon.ico
```

Windows 资源（exe 图标）由 `build.rs`（winresource）嵌入，需要 Windows SDK 的 `rc.exe`（本机缺失时仅警告跳过）。

## 发布产物（CI）

推送 `v*` 标签触发 `.github/workflows/release.yml`，自动下载 mihomo 内核与 Geo 资源并产出（命名对齐原版 Releases）：

| 平台 | 产物 |
|---|---|
| Windows x64 / arm64 | `Clash.Verge.Rust_{V}_{arch}-setup.exe`（NSIS 安装器）、`Clash.Verge.Rust_{V}_{arch}.zip`（便携版） |
| macOS aarch64 / x64 | `Clash.Verge.Rust_{V}_{arch}.dmg`、`Clash.Verge.Rust_{V}_{arch}.app.tar.gz`（ad-hoc 签名） |
| Linux amd64 / arm64 / armhf | `Clash.Verge.Rust_{V}_{arch}.deb`（dpkg-deb）；amd64/arm64 另有 `.rpm`（rpmbuild） |

- 内核：MetaCubeX/mihomo latest（版本源 `version.txt`；darwin 用 go122 变体、win-x64/linux-x64 用 v2 变体，映射对齐原版 prebuild.mjs）
- Geo：MetaCubeX/meta-rules-dat（Country.mmdb / ASN.mmdb / geoip.dat / geosite.dat）
- 本地复现：`scripts/fetch-sidecar.{sh,ps1}` + `scripts/installer.nsh`（NSIS）+ `scripts/Info.plist`（mac bundle）+ `scripts/clash-verge-cust.desktop`
- 注：Linux armhf 为交叉构建（multiarch armhf 依赖），如依赖解析失败可在 issue 反馈；CI 在 GitHub Actions 首次运行可能需要少量迭代修正

## 架构

```
crates/cv-core          # 无 GUI 的核心库（可独立测试）
├── dirs.rs             # 跨平台路径与内核定位
├── model.rs            # Verge / Profiles 数据模型（字段兼容原版 verge.yaml、profiles.yaml）
├── merge.rs            # YAML 深合并 + 原版扩展语法（prepend/append/override）
├── runtime.rs          # 运行时配置生成（含 Script 链/DNS 覆写/内置增强）、变更检测（重启 vs 热重载）
├── script.rs           # boa_engine JS 脚本执行（console 注入、JSON 双向）
├── clash_api.rs        # mihomo external-controller REST + WebSocket + /rules 客户端
├── supervisor.rs       # 内核进程管理（日志转发、Job Object / killpg 防孤儿）
├── sysproxy/           # 系统代理：windows(注册表) / macos(networksetup) / linux(gsettings)
├── singleton/          # 单实例：windows(互斥体) / unix(flock)
├── util.rs             # uid/secret、字节格式化、subscription-userinfo 解析等
└── logger.rs           # 文件 + stderr 日志

crates/cv-app           # egui 桌面应用
├── main.rs             # 入口：单实例、参数、窗口
├── app.rs              # eframe App：事件泵、托盘动作、页面路由、主题、Toast
├── state.rs            # GUI 状态（worker 事件的 UI 侧投影）
├── tray.rs             # 托盘菜单（对齐原版层级）与事件队列
├── elevate.rs          # 提权重启（runas / osascript / pkexec）
├── fonts.rs / icon.rs  # 中文字体加载、程序化图标
├── worker/             # 后台线程：std mpsc 命令 → tokio 异步执行
│   ├── mod.rs          # Worker：内核生命周期、运行时同步、订阅更新、代理守护、站点测试
│   ├── msgs.rs         # Cmd / Event 协议
│   └── tasks.rs        # /proxies、/rules 轮询、traffic/connections WebSocket、日志流
└── ui/                 # 首页 / 代理 / 订阅 / 连接 / 规则 / 日志 / 测试 / 设置
```

**线程模型**：egui 主线程 ↔ `std::sync::mpsc`（命令下行 / 事件上行）↔ worker 线程内的 tokio runtime。GUI 以 300ms 节流重绘消费事件，不阻塞渲染。

**配置同步策略**：修改影响监听的键（端口/EC/secret/TUN）→ 重启内核；仅规则类变更 → `PUT /configs?force=true` 热重载；切组/选节点 → REST 直改 + selected 持久化（重启后恢复）。

## 与原版的差异（已知限制）

- **服务模式**（`cv-service.exe`，仅 Windows）：安装后 mihomo 以 SYSTEM 运行、TUN 免应用提权；通过设置页"安装服务"按钮（UAC）部署，HTTP+token 本地通信
- **热键**：系统代理 / TUN / 显示窗口 三组全局热键（global-hotkey）
- **自动更新**：检查 GitHub Releases 新版本，Windows 下载 setup.exe 静默升级，其余平台跳转浏览器
- PAC 模式、UWP 回环解除、备份（本地 zip）/WebDAV 云备份、轻量模式（v2.6.1+ 批次已实现）
- 订阅 `rules/proxies/groups` 伴生条目（prepend/append 列表文件）已实现
- 未实现：Tailscale/链式代理编辑器、多语言界面（仅中文）、macOS/Linux 服务模式
- 界面为 egui 自绘，无 Web 前端
- 不读取原版用户数据；独立数据目录 + "从已安装导入"一键迁移

## 测试

```bash
cargo test    # cv-core：merge 深合并语义、script 链（规则追加/console 收集）
```

## License

同仓库内部使用，仅供学习研究。Clash Verge Rev 与 mihomo 的许可证归其原作者所有。
