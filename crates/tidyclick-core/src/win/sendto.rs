//! 扫描“发送到”子菜单：用户的 SendTo 文件夹（%APPDATA%\Microsoft\Windows\SendTo）里的文件。
//! 关闭时给文件加上隐藏属性，资源管理器就不会列出它（见 engine::toggle_ops）。
//! ContextMenuManager 也是这么做的，两边关掉的能互相认出来。

use std::path::{Path, PathBuf};

use windows::core::{Interface, HSTRING};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ};
use windows::Win32::UI::Shell::{IShellLinkW, SHGetFileInfoW, ShellLink, SHFILEINFOW, SHGFI_DISPLAYNAME, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

use crate::engine::is_disabled;
use crate::model::{ItemKind, Layer, MenuItem, Scene, Source, Target};
use crate::ops::Registry;
use crate::win::fileinfo::{hicon_to_png, png_data_url, source_for_file};

/// Windows 自带的几种“发送到”目标：压缩文件夹、桌面快捷方式、邮件收件人、文档
const SYSTEM_TYPES: &[&str] = &["zfsendtotarget", "desklink", "mapimail", "mydocs"];

pub fn send_to_dir() -> Option<PathBuf> {
    // 以别的账户的管理员身份运行时，用桌面上登录的那个人的（见 user.rs）
    let appdata = match crate::win::user::other() {
        Some(u) => u.appdata.clone()?,
        None => PathBuf::from(std::env::var_os("APPDATA")?),
    };
    let dir = appdata.join(r"Microsoft\Windows\SendTo");
    dir.is_dir().then_some(dir)
}

struct Shown {
    name: Option<String>,
    icon: Option<String>,
    /// 快捷方式指向的程序
    target: Option<String>,
}

/// 资源管理器里显示的名字（会按 desktop.ini 换成中文）和图标；快捷方式再看看指向哪里。
/// 这些都要用 COM，调用方负责在单独的线程里初始化。
unsafe fn describe(path: &Path) -> Shown {
    let p = HSTRING::from(path.to_string_lossy().as_ref());
    let mut fi = SHFILEINFOW::default();
    let flags = SHGFI_DISPLAYNAME | SHGFI_ICON | SHGFI_LARGEICON;
    let ok = SHGetFileInfoW(&p, FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut fi as *mut SHFILEINFOW), std::mem::size_of::<SHFILEINFOW>() as u32, flags) != 0;
    let mut shown = Shown { name: None, icon: None, target: None };
    if ok {
        let end = fi.szDisplayName.iter().position(|&c| c == 0).unwrap_or(fi.szDisplayName.len());
        shown.name = Some(String::from_utf16_lossy(&fi.szDisplayName[..end]).trim().to_string()).filter(|s| !s.is_empty());
        if !fi.hIcon.is_invalid() {
            shown.icon = hicon_to_png(fi.hIcon).map(|png| png_data_url(&png));
            let _ = DestroyIcon(fi.hIcon);
        }
    }
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
        shown.target = (|| {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            link.cast::<IPersistFile>().ok()?.Load(&p, STGM_READ).ok()?;
            let mut buf = [0u16; 520];
            link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..end])).filter(|s| !s.is_empty())
        })();
    }
    shown
}

pub fn scan_send_to(reg: &dyn Registry) -> Vec<MenuItem> {
    let Some(dir) = send_to_dir() else { return vec![] };
    let Ok(entries) = std::fs::read_dir(&dir) else { return vec![] };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| !p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("desktop.ini")))
        .collect();
    files.sort();

    // 显示名、图标、快捷方式目标都要用 COM，放到单独的线程里，不影响调用方的线程
    let shown: Vec<Shown> = {
        let files = files.clone();
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let out: Vec<Shown> = files.iter().map(|f| describe(f)).collect();
            CoUninitialize();
            out
        })
        .join()
        .unwrap_or_default()
    };

    files
        .into_iter()
        .enumerate()
        .map(|(i, f)| {
            let s = shown.get(i);
            let path = f.to_string_lossy().into_owned();
            let file_name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            let stem = f.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let link_target = s.and_then(|s| s.target.clone());
            let source = if SYSTEM_TYPES.contains(&ext.as_str()) {
                Source::windows()
            } else {
                source_for_file(link_target.as_deref())
            };
            let target = Target::File(path.clone());
            MenuItem {
                id: format!("sendto:{}", file_name.to_lowercase()),
                name: s.and_then(|s| s.name.clone()).unwrap_or(stem),
                kind: ItemKind::SendTo,
                layer: Layer::Classic,
                scenes: vec![Scene::SendTo],
                enabled: !is_disabled(reg, ItemKind::SendTo, &target),
                icon: s.and_then(|s| s.icon.clone()),
                source,
                submenu: false,
                extended: false,
                needs_restart: false,
                needs_admin: false,
                file: Some(link_target.clone().unwrap_or_else(|| path.clone())),
                detail: link_target.unwrap_or_else(|| path.clone()),
                locations: vec![path],
                file_types: vec![],
                raw_name: None,
                foreign: false,
                custom: false,
                locked: false,
                missing: false,
                hidden_in: vec![],
                titles: Default::default(),
                menu_rows: Default::default(),
                menu_icon: None,
                cost_ms: None,
                state_failed: false,
                target,
            }
        })
        .collect()
}
