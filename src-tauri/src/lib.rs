//! Tauri 外壳：把 tidyclick-core 的能力包装成前端可调用的命令。
//! 所有注册表读写都放到后台线程，界面不会卡。

mod data;
#[cfg(windows)]
mod uninstall;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use tauri::{AppHandle, Emitter, Manager, State};
use tidyclick_core::custom::CustomSpec;
use tidyclick_core::lang::local;
use tidyclick_core::engine::{ApplyOutcome, ClassicDone, ClassicJob, RestoreOutcome, State as CoreState};
use tidyclick_core::history::{HistoryStore, SnapshotView};
use tidyclick_core::model::{ApplyRequest, ExplorerStatus, ScanResult};
use tidyclick_core::{Engine, Error, Result};

type Shared = Arc<Mutex<Engine>>;

/// 在后台线程里拿着引擎干活
async fn with_engine<T, F>(engine: &State<'_, Shared>, f: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce(&mut Engine) -> Result<T> + Send + 'static,
{
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        // 之前有一次在持锁时出错：内存里的历史可能不完整，不再继续用它
        let mut e = engine.lock().map_err(|_| Error::Unsupported("Tidyclick 内部出错了，请关掉重新打开。".into()))?;
        let before = e.last_scanned_at();
        let out = f(&mut e);
        // 这次操作重新扫描过（扫描、应用、撤销都会），接着让 Windows 生成经典菜单
        if e.last_scanned_at() != before {
            if let Some(job) = e.classic_job() {
                generate_classic(engine.clone(), job);
            }
        }
        out
    })
    .await
    .map_err(|_| Error::Unsupported(internal_error()))?
}

static APP: OnceLock<AppHandle> = OnceLock::new();
/// 一次只生成一份；排队时又扫描过了，旧的就不生成了
static GENERATING: Mutex<()> = Mutex::new(());
static WANTED: AtomicU64 = AtomicU64::new(0);

/// 让 Windows 生成经典菜单（一两秒，在另外的小进程里），好了发给界面。这期间引擎照常可用
fn generate_classic(engine: Shared, job: ClassicJob) {
    let at = job.scanned_at();
    WANTED.store(at, Ordering::SeqCst);
    std::thread::spawn(move || {
        let _one = GENERATING.lock().unwrap_or_else(|p| p.into_inner());
        if WANTED.load(Ordering::SeqCst) != at {
            return;
        }
        let send = |done: &ClassicDone| {
            let update = engine.lock().ok().and_then(|mut e| e.finish_classic(done));
            if let (Some(update), Some(app)) = (update, APP.get()) {
                let _ = app.emit("classic", update);
            }
        };
        let done = job.run();
        send(&done);
        // 问到的先给界面看，没等到的位置再问一次
        if WANTED.load(Ordering::SeqCst) == at {
            if let Some(done) = job.retry(done) {
                send(&done);
            }
        }
    });
}

/// 后台线程出错时给用户看的话。详细原因已经由崩溃处理写进日志。
fn internal_error() -> String {
    match tidyclick_core::crash::log_path() {
        Some(p) => format!("出现内部错误，这次操作没有完成。详情已记录在 {}", p.display()),
        None => "出现内部错误，这次操作没有完成。".into(),
    }
}

#[tauri::command]
async fn scan(engine: State<'_, Shared>) -> Result<ScanResult> {
    with_engine(&engine, |e| e.scan()).await
}

/// 上次的扫描结果：打开时先显示它，同时在后台重新扫描。不用等引擎，读文件就行
#[tauri::command]
async fn cached_scan() -> Result<Option<ScanResult>> {
    let Some(dir) = data::dir() else { return Ok(None) };
    tauri::async_runtime::spawn_blocking(move || {
        let mut scan = tidyclick_core::engine::read_scan_cache(&dir.join(tidyclick_core::engine::SCAN_CACHE))?;
        // 这次是不是以管理员身份运行，和上次无关
        #[cfg(windows)]
        {
            scan.elevated = tidyclick_core::win::shell::is_elevated();
            scan.acting_for = tidyclick_core::win::acting_for();
        }
        scan.notice = None;
        Some(scan)
    })
    .await
    .map_err(|_| Error::Unsupported(internal_error()))
}

#[tauri::command]
async fn history(engine: State<'_, Shared>) -> Result<Vec<SnapshotView>> {
    with_engine(&engine, |e| Ok(e.history())).await
}

#[tauri::command]
async fn apply(engine: State<'_, Shared>, req: ApplyRequest) -> Result<ApplyOutcome> {
    with_engine(&engine, move |e| e.apply(&req)).await
}

// restart_explorer：改完要不要顺手重启资源管理器。界面会先问过用户，所以默认不重启。
// force：在 Tidyclick 之外被改过也照样撤销。界面会先提示用户，用户确认后才带上。

#[tauri::command]
async fn undo_change(engine: State<'_, Shared>, snapshot_id: String, change_id: String, restart_explorer: Option<bool>, force: Option<bool>) -> Result<CoreState> {
    with_engine(&engine, move |e| e.undo_change(&snapshot_id, &change_id, restart_explorer.unwrap_or(false), force.unwrap_or(false))).await
}

#[tauri::command]
async fn restore_before(engine: State<'_, Shared>, snapshot_id: String, restart_explorer: Option<bool>, force: Option<bool>) -> Result<RestoreOutcome> {
    with_engine(&engine, move |e| e.restore_before(&snapshot_id, restart_explorer.unwrap_or(false), force.unwrap_or(false))).await
}

#[tauri::command]
async fn undo_restore(engine: State<'_, Shared>, snapshot_id: String, restart_explorer: Option<bool>, force: Option<bool>) -> Result<CoreState> {
    with_engine(&engine, move |e| e.undo_restore(&snapshot_id, restart_explorer.unwrap_or(false), force.unwrap_or(false))).await
}

#[tauri::command]
async fn restart_explorer(engine: State<'_, Shared>) -> Result<()> {
    with_engine(&engine, |e| e.restart_explorer()).await
}

/// 重启资源管理器前看一眼：开着几个文件夹窗口、有没有正在复制的文件
#[tauri::command]
fn explorer_status() -> ExplorerStatus {
    #[cfg(windows)]
    {
        tidyclick_core::win::shell::explorer_status()
    }
    #[cfg(not(windows))]
    {
        ExplorerStatus::default()
    }
}

#[tauri::command]
async fn add_custom(engine: State<'_, Shared>, spec: CustomSpec) -> Result<ApplyOutcome> {
    with_engine(&engine, move |e| e.add_custom(&spec)).await
}

#[tauri::command]
async fn remove_custom(engine: State<'_, Shared>, item_id: String) -> Result<ApplyOutcome> {
    with_engine(&engine, move |e| e.remove_custom(&item_id)).await
}

#[cfg(not(windows))]
fn only_windows<T>() -> Result<T> {
    Err(Error::Unsupported("只支持 Windows".into()))
}

/// 主窗口的 HWND，对话框挡在它前面
#[cfg(windows)]
fn owner(app: &AppHandle) -> Option<isize> {
    app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize)
}

/// 在注册表编辑器里打开某个键
#[tauri::command]
async fn open_in_regedit(path: String) -> Result<()> {
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(move || tidyclick_core::win::shell::open_in_regedit(&path)).await.map_err(|_| Error::Unsupported(internal_error()))?
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        only_windows()
    }
}

/// 在资源管理器里显示某个文件
#[tauri::command]
fn reveal_path(path: String) -> Result<()> {
    #[cfg(windows)]
    {
        tidyclick_core::win::shell::reveal_in_explorer(&path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        only_windows()
    }
}

/// 打开本项目在 GitHub 上的页面（检查更新后“去下载”），或 Windows 设置里的右键菜单页面
#[tauri::command]
fn open_url(url: String) -> Result<()> {
    #[cfg(windows)]
    {
        tidyclick_core::win::shell::open_link(&url)
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        only_windows()
    }
}

/// 文件对话框上的文字，前端按界面语言给
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(windows), allow(dead_code))]
struct DialogText {
    title: String,
    /// 文件类型的名字，比如“程序”
    filter: String,
    /// “所有文件”
    all: String,
}

/// 选择一个程序（添加菜单项时用）
#[tauri::command]
async fn pick_program(app: AppHandle, text: DialogText) -> Result<Option<String>> {
    #[cfg(windows)]
    {
        use tidyclick_core::win::dialog::pick;
        let owner = owner(&app);
        tauri::async_runtime::spawn_blocking(move || pick(owner, &text.title, &[(text.filter.as_str(), "*.exe"), (text.all.as_str(), "*.*")]))
            .await
            .map_err(|_| Error::Unsupported(internal_error()))
    }
    #[cfg(not(windows))]
    {
        let _ = (app, text);
        only_windows()
    }
}

#[derive(serde::Serialize)]
struct ProgramInfo {
    /// 文件说明或产品名，没有时是文件名
    name: String,
    icon: Option<String>,
}

/// 程序的名字和图标，用来给新菜单项起默认名字
#[tauri::command]
async fn program_info(path: String) -> Result<ProgramInfo> {
    #[cfg(windows)]
    {
        use tidyclick_core::win::fileinfo::{icon_data_url, version_info};
        tauri::async_runtime::spawn_blocking(move || {
            let stem = std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let v = version_info(&path);
            let name = v
                .map(|v| if !v.product.trim().is_empty() { v.product } else { v.description })
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && s.chars().count() <= 40)
                .unwrap_or(stem);
            ProgramInfo { name, icon: icon_data_url(&path, 0) }
        })
        .await
        .map_err(|_| Error::Unsupported(internal_error()))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        only_windows()
    }
}

/// 网页上最大化按钮的位置（相对窗口内容的物理像素）。贴靠布局的透明子窗口要盖在它上面；按钮不显示时传 0 宽
#[tauri::command]
fn snap_area(app: AppHandle, x: i32, y: i32, w: i32, h: i32) {
    #[cfg(windows)]
    {
        let rect = (w > 0 && h > 0).then_some((x, y, w, h));
        let _ = app.run_on_main_thread(move || tidyclick_core::win::snap::place(rect));
    }
    #[cfg(not(windows))]
    {
        let _ = (app, x, y, w, h);
    }
}

/// 在网页的最大化按钮上面放一个透明的原生子窗口，让 Win11 能弹出贴靠布局。只在 Win11 上有
#[cfg(windows)]
fn attach_snap(app: &tauri::App) {
    use tidyclick_core::win::snap::{self, SnapEvent};
    if !tidyclick_core::win::os_info().win11 {
        return;
    }
    let Some(w) = app.get_webview_window("main") else { return };
    let Ok(hwnd) = w.hwnd() else { return };
    let handle = app.handle().clone();
    let _ = snap::attach(hwnd.0 as isize, move |e| {
        let payload = match e {
            SnapEvent::Hover(on) => serde_json::json!({ "kind": "hover", "on": on }),
            SnapEvent::Press(on) => serde_json::json!({ "kind": "press", "on": on }),
            SnapEvent::Click => serde_json::json!({ "kind": "click" }),
        };
        let _ = handle.emit("snap", payload);
    });
}

#[tauri::command]
fn relaunch_elevated(app: AppHandle) -> Result<()> {
    #[cfg(windows)]
    {
        tidyclick_core::win::shell::relaunch_elevated()?;
        app.exit(0);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err(Error::Unsupported("只支持 Windows".into()))
    }
}

fn build_engine(app: &AppHandle) -> Engine {
    debug_assert_eq!(app.config().identifier, data::IDENTIFIER, "data::IDENTIFIER must match tauri.conf.json");
    let dir = data::dir().or_else(|| app.path().app_data_dir().ok()).unwrap_or_else(|| std::env::temp_dir().join("Tidyclick"));
    let store = HistoryStore::load(&dir.join("history.json"));
    #[cfg(windows)]
    {
        let platform = tidyclick_core::win::WinPlatform::new(Some(dir.join("titles.json"))).with_menu_probe(std::env::current_exe().ok());
        Engine::new(Box::new(tidyclick_core::win::WinRegistry), Box::new(platform), store)
    }
    #[cfg(not(windows))]
    {
        Engine::new(Box::new(tidyclick_core::ops::MemRegistry::new()), Box::new(Unsupported), store)
    }
}

/// 非 Windows 平台：能编译、能打开界面，但扫描会提示只支持 Windows
#[cfg(not(windows))]
struct Unsupported;

#[cfg(not(windows))]
impl tidyclick_core::Platform for Unsupported {
    fn scan(&self, _: &dyn tidyclick_core::ops::Registry) -> Result<ScanResult> {
        Err(Error::Unsupported("Tidyclick 只支持 Windows 10 和 Windows 11".into()))
    }
    fn elevated(&self) -> bool {
        false
    }
    fn restart_explorer(&self) -> Result<()> {
        Ok(())
    }
}

/// 只开一个。已经有一个在运行时叫它把窗口显示出来，返回 false 让调用方直接退出。
#[cfg(windows)]
fn claim_single_instance() -> bool {
    use tidyclick_core::win::instance::{self, Acquire};
    match instance::acquire() {
        Acquire::First => true,
        Acquire::Running => {
            // 那一个可能刚启动、还没开始等通知，稍等再试几次
            for _ in 0..10 {
                if instance::signal_running() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            false
        }
        Acquire::RunningElevated => {
            if !instance::signal_running() {
                let text = local("Tidyclick 已经以管理员身份在运行，请在任务栏里切换到它。", "Tidyclick is already running as administrator. Switch to it from the taskbar.");
                tidyclick_core::win::shell::message_box("Tidyclick", text, false);
            }
            false
        }
    }
}

fn startup_failed(err: &str) {
    let mut detail = err.to_string();
    if err.to_lowercase().contains("webview") {
        detail.push_str(local(
            "\n\n可能是系统缺少 Microsoft Edge WebView2 运行库（Windows 10 上较常见）。在微软官网搜索“WebView2 Runtime”安装后再打开即可。",
            "\n\nThe Microsoft Edge WebView2 Runtime may be missing (common on Windows 10). Install it from Microsoft's website, then open Tidyclick again.",
        ));
    }
    tidyclick_core::crash::report(local("Tidyclick 没能启动", "Tidyclick couldn't start"), &detail);
}

/// `tidyclick.exe --scan-to=报告.json`：把看到的菜单项和 Windows 生成的经典菜单写进文件就退出。
/// 不开窗口、不抢前台、不改任何东西，Tidyclick 正开着时也能用。查图标、名字的问题时用它
#[cfg(windows)]
const SCAN_TO: &str = "--scan-to=";

#[cfg(windows)]
fn scan_to(path: &str) -> i32 {
    use tidyclick_core::win::{WinPlatform, WinRegistry};
    let platform = WinPlatform::new(None).with_menu_probe(std::env::current_exe().ok());
    let written = tidyclick_core::engine::look(Box::new(WinRegistry), Box::new(platform)).ok().and_then(|scan| {
        let json = serde_json::to_vec_pretty(&scan).ok()?;
        std::fs::write(path, json).ok()
    });
    if written.is_some() {
        0
    } else {
        1
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 扫描时带 --menu-probe 再启动的自己：只让 Windows 生成一份右键菜单交回去，不开窗口
    #[cfg(windows)]
    if let Some(code) = tidyclick_core::win::menuprobe::run_from_args() {
        std::process::exit(code);
    }
    // 提权时输入的可能是另一个账户的密码，先弄清该改谁的菜单（见 tidyclick_core::user）
    #[cfg(windows)]
    tidyclick_core::win::user::init(tidyclick_core::user::for_user_arg(std::env::args()).as_deref());
    #[cfg(windows)]
    if let Some(path) = std::env::args().find_map(|a| a.strip_prefix(SCAN_TO).map(str::to_string)) {
        std::process::exit(scan_to(&path));
    }
    data::migrate();
    tidyclick_core::crash::install(&data::log_dir());
    #[cfg(windows)]
    {
        // 卸载程序要求恢复右键菜单：不开窗口，做完就退出
        if std::env::args().any(|a| a == uninstall::ARG) {
            let code = if std::env::args().any(|a| a == "--confirmed") { uninstall::run_confirmed() } else { uninstall::run() };
            std::process::exit(code);
        }
        if !claim_single_instance() {
            return;
        }
    }

    // 记住窗口的大小、位置和是不是最大化。不记“显示没显示”：窗口要等前端画好第一帧才显示
    use tauri_plugin_window_state::StateFlags;
    let window_state = tauri_plugin_window_state::Builder::new()
        .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
        .with_filename("window.json")
        .build();

    let result = tauri::Builder::default()
        .plugin(window_state)
        .setup(|app| {
            let _ = APP.set(app.handle().clone());
            let engine: Shared = Arc::new(Mutex::new(build_engine(app.handle())));
            app.manage(engine);
            // 再打开一次 Tidyclick 时，把这个窗口叫到前面
            #[cfg(windows)]
            {
                let handle = app.handle().clone();
                tidyclick_core::win::instance::listen(move || {
                    if let Some(w) = handle.get_webview_window("main") {
                        let _ = w.unminimize();
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                });
            }
            #[cfg(windows)]
            attach_snap(app);
            // 窗口在前端画好第一帧后才显示；万一前端没起来，2.5 秒后也要显示出来
            if let Some(w) = app.get_webview_window("main") {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(2500));
                    if !w.is_visible().unwrap_or(true) {
                        let _ = w.show();
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![scan, cached_scan, history, apply, undo_change, restore_before, undo_restore, restart_explorer, explorer_status, relaunch_elevated, snap_area,
            add_custom, remove_custom, open_in_regedit, reveal_path, pick_program, program_info, open_url
        ])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        startup_failed(&e.to_string());
    }
}
