//! 让 Windows 自己生成经典右键菜单（“显示更多选项”那一页），预览照着画。
//!
//! 生成菜单要把各软件的菜单扩展加载进来跑一遍，和右键时资源管理器做的一样，
//! 所以放在单独的进程里：Tidyclick 带 --menu-probe 再启动自己，每个位置一个进程，同时跑。
//! 某个扩展卡住或崩溃只影响那个进程；超时没回来的部分不要，预览退回按注册表猜。
//! 只调用 QueryContextMenu 和 GetCommandString 读出菜单，从不调用 InvokeCommand，不会执行任何命令。

use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::core::{Interface, HSTRING, PSTR, PWSTR};
use windows::Win32::Foundation::{E_NOTIMPL, HWND};
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::System::Com::{CLSIDFromString, CoCreateInstance, CoInitializeEx, IDataObject, CLSCTX_INPROC_SERVER, COINIT, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CLASSES_ROOT, KEY_READ};
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{IContextMenu, IExplorerCommand, ILCreateFromPathW, ILFree, IShellExtInit, IShellFolder, SHBindToParent, SHGetDesktopFolder, GCS_VERBW};
use windows::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, DestroyMenu, GetMenuItemCount, GetMenuItemInfoW, HMENU, MENUITEMINFOW, MFT_OWNERDRAW, MFT_SEPARATOR, MIIM_BITMAP, MIIM_CHECKMARKS, MIIM_FTYPE, MIIM_ID, MIIM_STRING, MIIM_SUBMENU,
};

use crate::classic::{clean_label, component_of, fits, in_scene, HandlerAnswer, SceneAnswer};
use crate::model::{ClassicRow, ItemKind, MenuItem, Scene};
use crate::win::fileinfo::{menu_bitmap_png, png_data_url};
use crate::win::packaged::{item_array, take_pwstr, Samples};

/// 带这个参数启动时，Tidyclick 不开窗口，只生成一个位置的菜单写到标准输出，然后退出
pub const ARG: &str = "--menu-probe";

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// 所有位置一起等的最长时间
const BUDGET: Duration = Duration::from_secs(8);
/// 一个扩展用的时间超过这么多，就再量一次
const SLOW: Duration = Duration::from_millis(40);
const GIVE_UP: Duration = Duration::from_millis(1500);

/// 资源管理器右键时给的标志：CMF_EXPLORE | CMF_CANRENAME | CMF_ITEMMENU；按住 Shift 再加 CMF_EXTENDEDVERBS
const FLAGS: u32 = 0x4 | 0x10 | 0x80;
const EXTENDED: u32 = 0x100;
/// 空白处的菜单没有“重命名”，也不是“选中的东西”的菜单
const BACKGROUND_FLAGS: u32 = 0x4;
const FIRST_ID: u32 = 1;
const LAST_ID: u32 = 0x7FFF;
/// 一个子菜单最多记这么多行：预览里用不着更多
const MAX_CHILDREN: usize = 40;

/// 交给小进程的活
#[derive(Serialize, Deserialize)]
struct Request {
    path: PathBuf,
    /// 要的是桌面空白处的菜单（path 是桌面文件夹，Shell 扩展初始化时用）
    background: bool,
    /// Shell 扩展初始化时给它的类型键（相对于 HKCR）
    key: String,
    /// 要单独问的 Shell 扩展：项的 id 和 CLSID
    handlers: Vec<(String, String)>,
    /// 要问文字的静态命令（由组件处理的）：项的 id 和 CLSID
    commands: Vec<(String, String)>,
}

/// 小进程每做完一件事写一行，卡在后面的事上时前面的结果还在
#[derive(Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
enum Line {
    Menu { shift: bool, rows: Vec<ClassicRow> },
    Handler { id: String, ok: bool, not_implemented: bool, rows: Vec<ClassicRow>, cost_ms: u32 },
    Title { id: String, title: String },
}

/// 小进程的入口：命令行是 `tidyclick --menu-probe`，要做的事从标准输入读。返回退出码
pub fn run_from_args() -> Option<i32> {
    if std::env::args().nth(1).as_deref() != Some(ARG) {
        return None;
    }
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let Ok(req) = serde_json::from_str::<Request>(&input) else {
        return Some(2);
    };
    // 平时超时由 Tidyclick 来结束。它自己先退出了（扫描到一半关了窗口）就没人管，卡住的扩展会让这个进程一直留着，
    // 占着程序文件、更新时换不掉，所以到点自己结束
    std::thread::spawn(|| {
        std::thread::sleep(BUDGET + Duration::from_secs(2));
        quit(3);
    });
    unsafe {
        let _ = CoInitializeEx(None, COINIT(COINIT_APARTMENTTHREADED.0 | COINIT_DISABLE_OLE1DDE.0));
    }
    let emit = |line: &Line| {
        let mut out = std::io::stdout().lock();
        if serde_json::to_writer(&mut out, line).is_ok() {
            let _ = out.write_all(b"\n");
            let _ = out.flush();
        }
    };
    for shift in [false, true] {
        if let Some(rows) = unsafe { whole_menu(&req.path, req.background, shift) } {
            emit(&Line::Menu { shift, rows });
        }
    }
    // 上面生成过两次整个菜单，各个扩展的 DLL 都加载好了，这里量到的就是平时每次右键要等的时间
    for (id, clsid) in &req.handlers {
        let ask = || {
            let start = Instant::now();
            let line = unsafe { one_handler(&req, id, clsid) };
            (line, start.elapsed())
        };
        let (line, mut took) = ask();
        // 几个位置同时在问，碰上别的进程忙就会偏大：慢的再问一次，取快的那次。慢得离谱的不再等
        if (SLOW..GIVE_UP).contains(&took) {
            took = took.min(ask().1);
        }
        if let Some(mut line) = line {
            if let Line::Handler { cost_ms, .. } = &mut line {
                *cost_ms = took.as_millis() as u32;
            }
            emit(&line);
        }
    }
    for (id, clsid) in &req.commands {
        if let Some(title) = unsafe { command_title(&req.path, clsid) } {
            emit(&Line::Title { id: id.clone(), title });
        }
    }
    quit(0)
}

/// 立刻结束自己。不走正常退出：那要等加载进来的各个扩展收尾，有的会卡在那里
fn quit(code: u32) -> ! {
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), code);
    }
    std::process::exit(code as i32)
}

/// 父文件夹和对象在里面的相对 pidl。用完要 ILFree 第一个
struct Parsed {
    full: *mut ITEMIDLIST,
    parent: IShellFolder,
    last: *mut ITEMIDLIST,
}

impl Drop for Parsed {
    fn drop(&mut self) {
        unsafe { ILFree(Some(self.full)) };
    }
}

unsafe fn parse(path: &Path) -> Option<Parsed> {
    let full = ILCreateFromPathW(&HSTRING::from(path.as_os_str()));
    if full.is_null() {
        return None;
    }
    let mut last: *mut ITEMIDLIST = std::ptr::null_mut();
    match SHBindToParent::<IShellFolder>(full, Some(&mut last as *mut *mut ITEMIDLIST)) {
        Ok(parent) => Some(Parsed { full, parent, last }),
        Err(_) => {
            ILFree(Some(full));
            None
        }
    }
}

/// 右键这个对象（或桌面空白处）时的整个经典菜单。
/// 桌面要用整个命名空间的根，不是桌面那个文件夹：只有它带着“显示设置”“个性化”这些桌面才有的项
unsafe fn whole_menu(path: &Path, background: bool, shift: bool) -> Option<Vec<ClassicRow>> {
    let menu: IContextMenu = if background {
        SHGetDesktopFolder().ok()?.CreateViewObject(HWND::default()).ok()?
    } else {
        let p = parse(path)?;
        p.parent.GetUIObjectOf(HWND::default(), &[p.last as *const ITEMIDLIST], None).ok()?
    };
    let flags = if background { BACKGROUND_FLAGS } else { FLAGS } | if shift { EXTENDED } else { 0 };
    let hmenu = CreatePopupMenu().ok()?;
    let rows = if menu.QueryContextMenu(hmenu, 0, FIRST_ID, LAST_ID, flags).is_ok() { Some(walk(hmenu, Some(&menu))) } else { None };
    let _ = DestroyMenu(hmenu);
    rows
}

/// 单独问一个 Shell 扩展会加哪几行
unsafe fn one_handler(req: &Request, id: &str, clsid: &str) -> Option<Line> {
    let guid = CLSIDFromString(&HSTRING::from(clsid)).ok()?;
    let ext: IShellExtInit = CoCreateInstance(&guid, None, CLSCTX_INPROC_SERVER).ok()?;
    let p = parse(&req.path)?;
    let mut key = HKEY::default();
    let has_key = RegOpenKeyExW(HKEY_CLASSES_ROOT, &HSTRING::from(req.key.as_str()), None, KEY_READ, &mut key).is_ok();
    let init = if req.background {
        ext.Initialize(Some(p.full as *const ITEMIDLIST), None::<&IDataObject>, has_key.then_some(key))
    } else {
        match p.parent.GetUIObjectOf::<IDataObject>(HWND::default(), &[p.last as *const ITEMIDLIST], None) {
            Ok(data) => ext.Initialize(None, &data, has_key.then_some(key)),
            Err(e) => Err(e),
        }
    };
    if has_key {
        let _ = RegCloseKey(key);
    }
    if let Err(e) = init {
        return Some(Line::Handler { id: id.into(), ok: false, not_implemented: e.code() == E_NOTIMPL, rows: vec![], cost_ms: 0 });
    }
    let menu: IContextMenu = ext.cast().ok()?;
    let flags = if req.background { BACKGROUND_FLAGS } else { FLAGS };
    let hmenu = CreatePopupMenu().ok()?;
    let _ = menu.QueryContextMenu(hmenu, 0, FIRST_ID, LAST_ID, flags);
    let rows = walk(hmenu, None);
    let _ = DestroyMenu(hmenu);
    Some(Line::Handler { id: id.into(), ok: true, not_implemented: false, rows, cost_ms: 0 })
}

/// 静态命令交给组件处理（ExplorerCommandHandler）时，菜单里的文字由组件给，注册表里写的那句不会出现。
/// 软件把新旧两种菜单都登记上、Windows 只显示其中一份时（Notepad++），另一份在菜单里找不到，只能直接问
unsafe fn command_title(path: &Path, clsid: &str) -> Option<String> {
    let guid = CLSIDFromString(&HSTRING::from(clsid)).ok()?;
    let command: IExplorerCommand = CoCreateInstance(&guid, None, CLSCTX_INPROC_SERVER).ok()?;
    let title = command.GetTitle(&item_array(path)?).ok().and_then(take_pwstr)?;
    Some(clean_label(&title)).filter(|t| !t.is_empty())
}

/// 读出菜单的每一行，子菜单再往里看一层
unsafe fn walk(hmenu: HMENU, menu: Option<&IContextMenu>) -> Vec<ClassicRow> {
    let mut rows = read_rows(hmenu, menu);
    for (row, sub) in rows.iter_mut() {
        if let Some(sub) = sub {
            row.children = trim(read_rows(*sub, None).into_iter().map(|(r, _)| r).collect());
        }
    }
    rows.into_iter().map(|(r, _)| r).collect()
}

/// 子菜单里首尾的分隔线、连着的分隔线不要；只剩占位的空行时就是空的。太长的只留前面一段
fn trim(rows: Vec<ClassicRow>) -> Vec<ClassicRow> {
    let mut out: Vec<ClassicRow> = Vec::with_capacity(rows.len());
    for r in rows.into_iter().take(MAX_CHILDREN) {
        if !r.sep || out.last().is_some_and(|l| !l.sep) {
            out.push(r);
        }
    }
    while out.last().is_some_and(|l| l.sep) {
        out.pop();
    }
    out
}

/// 一层菜单的每一行，带子菜单的连它的句柄一起
unsafe fn read_rows(hmenu: HMENU, menu: Option<&IContextMenu>) -> Vec<(ClassicRow, Option<HMENU>)> {
    let n = GetMenuItemCount(Some(hmenu)).max(0) as u32;
    let mut rows = Vec::with_capacity(n as usize);
    for pos in 0..n {
        let mut buf = [0u16; 512];
        let mut mii = MENUITEMINFOW {
            cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU | MIIM_STRING | MIIM_BITMAP | MIIM_CHECKMARKS,
            dwTypeData: PWSTR(buf.as_mut_ptr()),
            cch: (buf.len() - 1) as u32,
            ..Default::default()
        };
        if GetMenuItemInfoW(hmenu, pos, true, &mut mii).is_err() {
            continue;
        }
        if mii.fType.0 & MFT_SEPARATOR.0 != 0 {
            rows.push((ClassicRow::separator(), None));
            continue;
        }
        let label = if mii.fType.0 & MFT_OWNERDRAW.0 != 0 { String::new() } else { clean_label(&String::from_utf16_lossy(&buf[..(mii.cch as usize).min(buf.len())])) };
        let verb = match menu {
            Some(m) if (FIRST_ID..=LAST_ID).contains(&mii.wID) => command_verb(m, (mii.wID - FIRST_ID) as usize),
            _ => None,
        };
        // 画出来的行（owner-draw）读不到文字，也认不出是谁的，跳过
        if label.is_empty() && verb.is_none() {
            continue;
        }
        let sub = (!mii.hSubMenu.is_invalid()).then_some(mii.hSubMenu);
        // -1 是“弹出时叫我来画”（HBMMENU_CALLBACK），1 到 11 是系统的关闭、最小化这类符号
        // 老式的扩展（7-Zip、百度网盘）把图标放在“没选中时的标记”（hbmpUnchecked）里
        let bmp = mii.hbmpItem;
        let drawn = bmp.0 as isize == -1;
        let picture = |b: HBITMAP| {
            if (-1..=11).contains(&(b.0 as isize)) {
                None
            } else {
                menu_bitmap_png(b).map(|p| png_data_url(&p))
            }
        };
        let icon = picture(bmp).or_else(|| picture(mii.hbmpUnchecked));
        rows.push((ClassicRow { label, submenu: sub.is_some(), verb, icon, drawn, ..Default::default() }, sub));
    }
    rows
}

/// 这一行的命令名：静态命令是注册表里的键名，打包扩展是它的 CLSID
unsafe fn command_verb(menu: &IContextMenu, offset: usize) -> Option<String> {
    let mut buf = [0u16; 260];
    menu.GetCommandString(offset, GCS_VERBW, None, PSTR(buf.as_mut_ptr() as *mut u8), buf.len() as u32).ok()?;
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let verb = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    (!verb.is_empty()).then_some(verb)
}

fn samples() -> Option<Vec<(Scene, PathBuf, bool, &'static str)>> {
    let Samples { file, image, folder, desktop, drive } = Samples::new()?;
    Some(vec![
        (Scene::File, file, false, "*"),
        (Scene::Image, image, false, "*"),
        (Scene::Folder, folder, false, "Directory"),
        (Scene::Background, desktop, true, r"Directory\Background"),
        (Scene::Drive, drive, false, "Drive"),
    ])
}

/// 跑着的一个小进程
struct Running {
    scene: Scene,
    child: std::process::Child,
    reader: std::thread::JoinHandle<()>,
    lines: Arc<Mutex<Vec<Line>>>,
}

/// 每个位置起一个小进程去问，最多等 BUDGET。items：扫描出来的经典菜单项（要单独问的 Shell 扩展从这里来）；
/// only：只问这几个位置
pub fn probe(exe: &Path, items: &[MenuItem], only: Option<&[Scene]>) -> Vec<(Scene, SceneAnswer)> {
    let Some(samples) = samples() else {
        return vec![];
    };
    let mut running = vec![];
    let mut out = vec![];
    for (scene, path, background, key) in samples.into_iter().filter(|(s, ..)| only.is_none_or(|o| o.contains(s))) {
        let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default();
        let handlers = items
            .iter()
            .filter(|i| i.kind == ItemKind::ShellEx && in_scene(i, scene) && fits(i, scene, &ext))
            .filter_map(|i| match &i.target {
                crate::model::Target::Handler { clsid, .. } => Some((i.id.clone(), clsid.clone())),
                _ => None,
            })
            .collect();
        let commands = items.iter().filter(|i| in_scene(i, scene) && fits(i, scene, &ext)).filter_map(|i| Some((i.id.clone(), component_of(i, items)?.to_string()))).collect();
        let req = Request { path, background, key: key.into(), handlers, commands };
        let Ok(input) = serde_json::to_vec(&req) else {
            continue;
        };
        let Ok(mut child) = Command::new(exe).arg(ARG).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW).spawn() else {
            out.push((scene, SceneAnswer::default()));
            continue;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&input);
        }
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            out.push((scene, SceneAnswer::default()));
            continue;
        };
        let lines = Arc::new(Mutex::new(Vec::new()));
        let sink = lines.clone();
        let reader = std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Ok(l) = serde_json::from_str::<Line>(&line) {
                    sink.lock().unwrap_or_else(|e| e.into_inner()).push(l);
                }
            }
        });
        running.push(Running { scene, child, reader, lines });
    }
    let deadline = Instant::now() + BUDGET;
    for mut r in running {
        let finished = loop {
            match r.child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
                _ => {
                    let _ = r.child.kill();
                    let _ = r.child.wait();
                    break false;
                }
            }
        };
        let _ = r.reader.join();
        let lines = std::mem::take(&mut *r.lines.lock().unwrap_or_else(|e| e.into_inner()));
        let mut answer = SceneAnswer::default();
        for line in lines {
            match line {
                Line::Menu { shift: false, rows } => answer.normal = Some(rows),
                Line::Menu { shift: true, rows } => answer.shift = Some(rows),
                Line::Handler { id, ok, not_implemented, rows, cost_ms } => {
                    answer.costs.insert(id.clone(), cost_ms);
                    answer.handlers.insert(id, if ok { HandlerAnswer::Rows(rows) } else { HandlerAnswer::Failed { not_implemented } });
                }
                Line::Title { id, title } => {
                    answer.titles.insert(id, title);
                }
            }
        }
        answer.finished = finished && answer.normal.is_some();
        out.push((r.scene, answer));
    }
    out
}
