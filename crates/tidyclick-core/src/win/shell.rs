//! 和资源管理器、权限打交道的几件事。

use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::{Duration, Instant};

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, TerminateProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE};
use windows::Win32::UI::Shell::{IsUserAnAdmin, SHChangeNotify, ShellExecuteExW, ShellExecuteW, SEE_MASK_NOCLOSEPROCESS, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetShellWindow, GetWindowThreadProcessId, IsWindowVisible, MessageBoxW, PostMessageW, IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_SETFOREGROUND,
    MB_TOPMOST, MB_YESNO, SW_SHOWNORMAL,
};

use crate::error::{Error, Result};
use crate::model::ExplorerStatus;
use crate::win::instance;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn is_elevated() -> bool {
    unsafe { IsUserAnAdmin().as_bool() }
}

/// 以管理员身份重新打开自己。成功后调用方应退出当前进程。
/// 先放开单实例锁，不然新开的那个会以为已经有一个在运行，直接退出。
/// 把自己是谁带过去：用户在提权框里输入的可能是另一个管理员账户的密码，那样新开的程序会以那个账户运行，
/// 它要靠这个参数知道该改谁的菜单（见 user.rs）。
pub fn relaunch_elevated() -> Result<()> {
    let exe = std::env::current_exe()?;
    let args = crate::win::user::current_sid().map(|sid| HSTRING::from(format!("{}{sid}", crate::user::FOR_USER)));
    let params = args.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr()));
    instance::release();
    let r = unsafe { ShellExecuteW(None, w!("runas"), &HSTRING::from(exe.as_os_str()), params, PCWSTR::null(), SW_SHOWNORMAL) };
    // 返回值大于 32 表示成功；用户在 UAC 里点了“否”会得到错误
    if r.0 as isize > 32 {
        Ok(())
    } else {
        let _ = instance::acquire();
        Err(Error::Unsupported("没有获得管理员权限".into()))
    }
}

/// 以管理员身份再运行一次自己，等它结束，返回它的退出码。用户在提权框里点“否”时返回 NeedsElevation
pub fn run_elevated_and_wait(args: &str) -> Result<u32> {
    let exe = HSTRING::from(std::env::current_exe()?.as_os_str());
    let params = HSTRING::from(args);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).map_err(|_| Error::NeedsElevation)?;
        if info.hProcess.is_invalid() {
            return Ok(0);
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        Ok(code)
    }
}

/// 问一句“是 / 否”，用户点“是”返回 true
pub fn ask(title: &str, text: &str) -> bool {
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND | MB_TOPMOST) == IDYES }
}

/// 系统提示框。窗口还没出来或者已经坏掉时也能显示。error 为假时用“信息”图标。
pub fn message_box(title: &str, text: &str, error: bool) {
    let icon = if error { MB_ICONERROR } else { MB_ICONINFORMATION };
    unsafe {
        let _ = MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), MB_OK | icon | MB_SETFOREGROUND | MB_TOPMOST);
    }
}

/// 重启资源管理器会关掉所有文件夹窗口，也会打断正在进行的复制。先数一数。
pub fn explorer_status() -> ExplorerStatus {
    unsafe {
        let mut windows = 0u32;
        let mut prev: Option<HWND> = None;
        for _ in 0..512 {
            let Ok(h) = FindWindowExW(None, prev, w!("CabinetWClass"), PCWSTR::null()) else { break };
            if IsWindowVisible(h).as_bool() {
                windows += 1;
            }
            prev = Some(h);
        }
        // 复制、移动、删除时出现的进度窗口
        let busy = FindWindowW(w!("OperationStatusWindow"), PCWSTR::null()).is_ok_and(|h| IsWindowVisible(h).as_bool());
        ExplorerStatus { windows, busy }
    }
}

pub fn notify_assoc_changed() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// 注册表编辑器记住的“上次停留的键”
const REGEDIT: &str = r"Software\Microsoft\Windows\CurrentVersion\Applets\Regedit";

/// 在注册表编辑器里打开某个键。regedit 打开时会跳到它上次停留的键（LastKey），
/// 所以先把 LastKey 改成要看的键，再另开一个 regedit（-m：已经开着一个时也另开一个，这样它会重新读 LastKey）。
/// regedit 需要管理员权限时，系统会弹出确认框；用户点“否”不算出错。
pub fn open_in_regedit(path: &str) -> Result<()> {
    let path = path.trim().trim_end_matches('\\');
    if !path.to_ascii_uppercase().starts_with("HKEY_") {
        return Err(Error::Unsupported("这不是注册表位置".into()));
    }
    // 以别的账户的管理员身份运行时，“当前用户”指的是桌面上登录的那个人（见 user.rs）。
    // regedit 和我们一样以管理员账户运行，它的 HKEY_CURRENT_USER 是管理员的，要换成 HKEY_USERS 下他的那一块
    let path = match crate::win::user::sid() {
        Some(sid) if path.to_ascii_uppercase().starts_with(r"HKEY_CURRENT_USER\") => format!(r"HKEY_USERS\{sid}\{}", &path[18..]),
        _ => path.to_string(),
    };
    // 树的根节点叫“计算机”（英文系统叫 Computer），LastKey 要带上它。沿用 regedit 自己记下的写法。
    // regedit 的设置在运行它的账户下，所以这里直接用 HKEY_CURRENT_USER，不跟着换
    let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let root = hkcu
        .open_subkey(REGEDIT)
        .ok()
        .and_then(|k| crate::win::reg::get_str(&k, "LastKey"))
        .and_then(|s| s.split('\\').next().map(str::to_string))
        .filter(|r| !r.is_empty() && !r.to_ascii_uppercase().starts_with("HKEY_"))
        .unwrap_or_else(|| if ui_is_chinese() { "计算机".into() } else { "Computer".into() });
    let (key, _) = hkcu.create_subkey(REGEDIT)?;
    key.set_value("LastKey", &format!("{root}\\{path}"))?;
    let r = unsafe { ShellExecuteW(None, w!("open"), w!("regedit.exe"), w!("-m"), PCWSTR::null(), SW_SHOWNORMAL) };
    // 大于 32 是成功；5 是用户在权限确认框里点了“否”
    match r.0 as isize {
        n if n > 32 || n == 5 => Ok(()),
        _ => Err(Error::Unsupported("没能打开注册表编辑器".into())),
    }
}

/// 在资源管理器里打开文件所在的文件夹，并选中它
pub fn reveal_in_explorer(path: &str) -> Result<()> {
    let p = std::path::Path::new(path.trim());
    if !p.is_absolute() || !p.exists() {
        return Err(Error::NotFound("找不到这个文件，可能已经被删除或移动".into()));
    }
    Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", p.display())).spawn()?;
    Ok(())
}

/// 项目主页，检查更新时打开它的发布页
pub const HOMEPAGE: &str = "https://github.com/Astarxi/Tidyclick";

/// Windows 设置里自己的右键菜单页面，有新版菜单的电脑才有（见 super::new_menu）
pub const MENU_SETTINGS: &str = "ms-settings:personalization-contextmenu";

/// 打开本项目在 GitHub 上的页面，或 Windows 设置里的右键菜单页面。只认这两种地址，别的一概不开
pub fn open_link(url: &str) -> Result<()> {
    let ok = url == HOMEPAGE || url == MENU_SETTINGS || url.strip_prefix(HOMEPAGE).is_some_and(|rest| rest.starts_with('/') && !rest.contains(['"', ' ', '\\']));
    if !ok {
        return Err(Error::Unsupported("只能打开 Tidyclick 在 GitHub 上的页面".into()));
    }
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    if r.0 as isize > 32 {
        Ok(())
    } else if url == MENU_SETTINGS {
        Err(Error::Unsupported("没能打开 Windows 设置".into()))
    } else {
        Err(Error::Unsupported("没能打开浏览器".into()))
    }
}

/// 界面语言是不是中文
pub fn ui_is_chinese() -> bool {
    // LANG_CHINESE = 0x04，取语言 ID 的低 10 位
    (unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff) == 0x04
}

pub(crate) fn shell_pid() -> Option<u32> {
    unsafe {
        let hwnd = GetShellWindow();
        if hwnd.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        (pid != 0).then_some(pid)
    }
}

fn wait_until(timeout: Duration, mut f: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// 重启资源管理器：先请它正常退出（和“按住 Ctrl+Shift 右键任务栏 → 退出资源管理器”一样），
/// 8 秒还没退才强制结束，然后重新启动。我们是管理员时用降权方式启动，避免资源管理器以管理员身份运行。
/// 界面上会先用 explorer_status 提醒用户，用户确认后才会调到这里。
pub fn restart_explorer(elevated: bool) -> Result<()> {
    unsafe {
        if let Some(pid) = shell_pid() {
            let proc = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid).map_err(|e| Error::Unsupported(format!("无法重启资源管理器：{e}")))?;
            if let Ok(tray) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
                let _ = PostMessageW(Some(tray), 0x5B4, WPARAM(0), LPARAM(0));
            }
            if WaitForSingleObject(proc, 8000).0 != 0 {
                let _ = TerminateProcess(proc, 1);
                WaitForSingleObject(proc, 3000);
            }
            let _ = CloseHandle(proc);
        }
    }
    // 系统有时会自己把它拉起来，先等一下
    if wait_until(Duration::from_millis(1500), || shell_pid().is_some()) {
        return Ok(());
    }
    let windir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let explorer = format!(r"{windir}\explorer.exe");
    let spawned = if elevated {
        Command::new(format!(r"{windir}\System32\runas.exe")).args(["/trustlevel:0x20000", &explorer]).creation_flags(CREATE_NO_WINDOW).spawn()
    } else {
        Command::new(&explorer).spawn()
    };
    spawned.map_err(|e| Error::Unsupported(format!("无法启动资源管理器：{e}")))?;
    wait_until(Duration::from_secs(6), || shell_pid().is_some());
    Ok(())
}
