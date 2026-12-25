//! Windows 平台实现。

pub mod fileinfo;
pub mod instance;
pub mod menuicons;
pub mod menuprobe;
pub mod packaged;
pub mod reg;
pub mod scan;
pub mod dialog;
pub mod sendto;
pub mod shell;
pub mod shellnew;
pub mod snap;
pub mod user;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use windows::core::Interface;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, IServiceProvider, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    IFolderView2, IShellBrowser, IShellWindows, SID_STopLevelBrowser, ShellWindows, CSIDL_DESKTOP, FOLDERFLAGS, FOLDERVIEWMODE, FWF_AUTOARRANGE, FWF_NOICONS, FWF_SNAPTOGRID, SWC_DESKTOP, SWFO_NEEDDISPATCH,
};

use crate::engine::{classic_enabled, classic_lapsed, Platform, MENU_CLSIDS};
use crate::error::{Error, Result};
use crate::history::now_ms;
use crate::model::{DesktopView, ItemKind, OsInfo, ScanResult, Scene};
use crate::ops::{Data, Hive, Registry};

pub use reg::WinRegistry;

pub fn os_info() -> OsInfo {
    let build = reg::open(Hive::Hklm, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .and_then(|k| reg::get_str(&k, "CurrentBuildNumber"))
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0);
    OsInfo { build, win11: build >= 22000 }
}

/// 有没有换上 2026 年 11 月的新版右键菜单（可以在 Windows 设置里自己调的那种）。
/// 微软分批推送：更新装上后新菜单的组件就登记好了，但要等轮到这台电脑，这项功能才打开
fn new_menu(reg: &dyn Registry) -> bool {
    /// 新版菜单在 Windows 功能开关里的编号
    const FEATURE: u32 = 60813048;
    const DISABLED: i32 = 1;
    reg.key_exists(Hive::Hklm, MENU_CLSIDS[1]).unwrap_or(false) && feature_state(FEATURE) != Some(DISABLED)
}

/// 问 Windows 一项分批推送的功能现在是什么状态：0 默认，1 关，2 开。旧系统没有这个接口
fn feature_state(id: u32) -> Option<i32> {
    use windows::core::{s, w};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    unsafe {
        let lib = LoadLibraryW(w!("api-ms-win-core-featurestaging-l1-1-0.dll")).ok()?;
        let f = GetProcAddress(lib, s!("GetFeatureEnabledState"))?;
        let f: unsafe extern "system" fn(u32, i32) -> i32 = std::mem::transmute(f);
        Some(f(id, 0))
    }
}

/// 资源管理器缓存的“新建”菜单列表。改了 ShellNew 后清掉，下次打开菜单时它会重新生成
const SHELL_NEW_CACHE: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Discardable\PostSetup\ShellNew";

/// 以别的账户的管理员身份运行时，改的是谁的菜单（见 user.rs）
pub fn acting_for() -> Option<String> {
    user::other().map(|u| u.name.clone())
}

pub struct WinPlatform {
    /// 存打包扩展标题的文件（titles.json）
    titles: Option<PathBuf>,
    /// Tidyclick 自己的程序文件。有它时，扫描会带 --menu-probe 再启动它，让 Windows 生成经典菜单（见 menuprobe）
    helper: Option<PathBuf>,
}

impl WinPlatform {
    pub fn new(titles: Option<PathBuf>) -> Self {
        Self { titles, helper: None }
    }

    pub fn with_menu_probe(mut self, exe: Option<PathBuf>) -> Self {
        self.helper = exe;
        self
    }
}

/// 系统自己的文件夹图标：Folder\DefaultIcon，一般是 imageres.dll,-3（“新建”里的“文件夹”用的就是它）
fn folder_icon() -> Option<String> {
    let spec = [Hive::Hkcu, Hive::Hklm]
        .into_iter()
        .find_map(|h| reg::open(h, r"Software\Classes\Folder\DefaultIcon").and_then(|k| reg::get_str(&k, "")))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| r"%SystemRoot%\System32\imageres.dll,-3".into());
    let (path, index) = fileinfo::parse_icon_spec(&spec);
    fileinfo::icon_data_url(&path, index)
}

/// 桌面现在的“查看”设置。在桌面上改过后，资源管理器要到退出时才写进注册表，所以先直接问它；
/// 问不到（资源管理器没在运行、没按时回答）再看注册表
fn desktop_view(reg: &dyn Registry) -> Option<DesktopView> {
    const BAG: &str = r"Software\Microsoft\Windows\Shell\Bags\1\Desktop";
    const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
    const BUDGET: Duration = Duration::from_millis(800);
    let number = |path: &str, name: &str| match reg.get(Hive::Hkcu, path, name) {
        Ok(Some(Data::Dword(v))) => Some(v),
        _ => None,
    };
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(unsafe { live_desktop() });
    });
    let (icon_size, flags) = rx.recv_timeout(BUDGET).ok().flatten().or_else(|| Some((number(BAG, "IconSize")?, number(BAG, "FFlags")?)))?;
    let has = |flag: FOLDERFLAGS| flags & flag.0 as u32 != 0;
    Some(DesktopView {
        icon_size,
        auto_arrange: has(FWF_AUTOARRANGE),
        snap_to_grid: has(FWF_SNAPTOGRID),
        show_icons: !has(FWF_NOICONS) && number(ADVANCED, "HideIcons") != Some(1),
    })
}

/// 直接问桌面那个窗口：图标大小和 FOLDERFLAGS。只读，不改任何设置
unsafe fn live_desktop() -> Option<(u32, u32)> {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let view = (|| {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER).ok()?;
        let mut hwnd = 0;
        let desktop = windows.FindWindowSW(&VARIANT::from(CSIDL_DESKTOP as i32), &VARIANT::default(), SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH).ok()?;
        let browser: IShellBrowser = desktop.cast::<IServiceProvider>().ok()?.QueryService(&SID_STopLevelBrowser).ok()?;
        let view: IFolderView2 = browser.QueryActiveShellView().ok()?.cast().ok()?;
        let (mut mode, mut size) = (FOLDERVIEWMODE::default(), 0);
        view.GetViewModeAndIconSize(&mut mode, &mut size).ok()?;
        Some((u32::try_from(size).ok()?, view.GetCurrentFolderFlags().ok()?))
    })();
    CoUninitialize();
    view
}

/// 预览上方示例对象在资源管理器里的图标：报告.docx 和 截图.png 按类型取（跟着默认打开它的应用），
/// 桌面和磁盘用系统图标库里的（imageres.dll 的 183 号是桌面，32 号是普通硬盘）
fn sample_icons() -> BTreeMap<Scene, String> {
    let mut icons: BTreeMap<Scene, String> = std::thread::spawn(|| {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let icons = [(Scene::File, ".docx"), (Scene::Image, ".png")]
            .into_iter()
            .filter_map(|(scene, ext)| fileinfo::shell_icon(ext, true).map(|icon| (scene, icon)))
            .collect();
        unsafe { CoUninitialize() };
        icons
    })
    .join()
    .unwrap_or_default();
    let imageres = format!(r"{}\System32\imageres.dll", fileinfo::system_root());
    for (scene, index) in [(Scene::Background, -183), (Scene::Drive, -32)] {
        if let Some(icon) = fileinfo::icon_data_url(&imageres, index) {
            icons.insert(scene, icon);
        }
    }
    icons
}

impl Platform for WinPlatform {
    fn scan(&self, reg: &dyn Registry) -> Result<ScanResult> {
        let os = os_info();
        let new_menu = os.win11 && new_menu(reg);
        // 三块互不相干，同时扫。另外两个线程各用一个 WinRegistry（它没有状态；WinPlatform 总是和它搭配）
        let titles = self.titles.as_deref();
        let (mut items, packaged, others, phone_scenes, icons) = std::thread::scope(|s| {
            let p = s.spawn(|| packaged::scan_packaged(&WinRegistry, os.win11, titles));
            let icons = s.spawn(|| (sample_icons(), if os.win11 { menuicons::menu_icons() } else { Default::default() }, os.win11.then(menuicons::open_icons)));
            let phone = s.spawn(|| if os.win11 { packaged::send_to_phone(&WinRegistry) } else { vec![] });
            let o = s.spawn(|| {
                let mut v = shellnew::scan_shell_new(&WinRegistry);
                v.extend(sendto::scan_send_to(&WinRegistry));
                v
            });
            let c = scan::scan_classic(reg);
            (c, p.join().unwrap_or_default(), o.join().unwrap_or_default(), phone.join().unwrap_or_default(), icons.join().unwrap_or_default())
        });
        let (sample_icons, menu_icons, open_icons) = icons;
        scan::name_handler_verbs(&mut items, &packaged.commands);
        let ai_actions = packaged.ai_actions;
        items.extend(packaged.items);
        items.extend(others);
        // 应用包自带的“新建”项和注册表里同一种文件重复时，只留注册表里那个（它能开关）
        let registered: std::collections::HashSet<String> = items.iter().filter(|i| i.kind == ItemKind::ShellNew && !i.locked).map(|i| i.id.clone()).collect();
        items.retain(|i| !(i.locked && i.kind == ItemKind::ShellNew && registered.contains(&i.id)));
        items.sort_by(|a, b| a.source.system.cmp(&b.source.system).then_with(|| a.source.name.cmp(&b.source.name)).then_with(|| a.name.cmp(&b.name)));
        Ok(ScanResult {
            items,
            classic_menu: os.win11 && classic_enabled(reg, new_menu),
            classic_lapsed: classic_lapsed(reg, new_menu),
            new_menu,
            elevated: shell::is_elevated(),
            acting_for: acting_for(),
            os,
            scanned_at: now_ms(),
            notice: None,
            folder_icon: folder_icon(),
            phone_scenes,
            ai_actions,
            desktop: desktop_view(reg),
            sample_icons,
            menu_icons,
            open_icons,
            classic_rows: Default::default(),
            classic_off: vec![],
        })
    }

    fn menu_prober(&self) -> Option<crate::engine::MenuProber> {
        // 以别的账户的管理员权限运行时，小进程看到的是那个账户的菜单，不是登录的人的，就不问了
        let exe = self.helper.clone().filter(|_| user::other().is_none())?;
        Some(std::sync::Arc::new(move |items: &[crate::model::MenuItem], only: Option<&[Scene]>| menuprobe::probe(&exe, items, only)))
    }

    fn elevated(&self) -> bool {
        shell::is_elevated()
    }

    fn restart_explorer(&self) -> Result<()> {
        // 资源管理器是登录的那个人的。以别的账户运行的我们没法用他的身份把它重新打开，
        // 关掉了就开不回来，所以干脆不动
        if user::other().is_some() {
            return Err(Error::Unsupported("Tidyclick 是用另一个账户的管理员权限打开的，没法替你重启资源管理器。注销后重新登录，改动就会生效".into()));
        }
        shell::restart_explorer(shell::is_elevated())
    }

    fn notify_changed(&self) {
        // 这是资源管理器自己的缓存（Discardable），删掉是安全的；删不掉（比如被别的工具锁住）也没关系
        let _ = WinRegistry.delete_value(Hive::Hkcu, SHELL_NEW_CACHE, "Classes");
        shell::notify_assoc_changed();
    }
}
