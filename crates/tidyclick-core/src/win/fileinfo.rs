//! 程序文件相关：命令行里的 exe、文件版本信息（出品方 / 产品名）、图标、本地化字符串。

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::Engine as _;
use windows::core::HSTRING;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES};
use windows::Win32::UI::Shell::{SHDefExtractIconW, SHGetFileInfoW, SHLoadIndirectString, SHFILEINFOW, SHGFI_FLAGS, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

use crate::model::Source;
use crate::names::{app_key, clean_app_name, folder_words, identify, is_code_name, is_placeholder, maker, meaningful_leaf, parent_dir, program_in_command, related, Facts, Identity, Program, Registered};
use crate::ops::Hive;
use crate::win::reg::{get_str, open};

/// 展开 %SystemRoot% 这类环境变量
pub fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        let tail = &rest[a + 1..];
        match tail.find('%') {
            Some(b) => {
                let name = &tail[..b];
                match std::env::var(name) {
                    Ok(v) if !name.is_empty() => out.push_str(&v),
                    _ => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &tail[b + 1..];
            }
            None => {
                out.push('%');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn system_root() -> String {
    std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())
}

pub fn is_system_path(p: &str) -> bool {
    let l = p.to_lowercase();
    let root = system_root().to_lowercase();
    l.starts_with(&root) || l.starts_with(r"c:\windows\")
}

fn resolve_bare(name: &str) -> String {
    if name.contains('\\') || name.contains('/') {
        return name.to_string();
    }
    let sys = Path::new(&system_root()).join("System32").join(name);
    if sys.exists() {
        return sys.to_string_lossy().into_owned();
    }
    let win = Path::new(&system_root()).join(name);
    if win.exists() {
        return win.to_string_lossy().into_owned();
    }
    name.to_string()
}

/// 命令里只写了程序名（powershell.exe）时，像 Windows 那样找：先看登记过的“App Paths”，再按 PATH 里的文件夹找。
/// 写了路径的不用找，给 None
fn search_program(name: &str) -> Option<String> {
    if name.contains(['\\', '/']) {
        return None;
    }
    let name = if name.contains('.') { name.to_string() } else { format!("{name}.exe") };
    let listed = [Hive::Hkcu, Hive::Hklm].into_iter().find_map(|h| get_str(&open(h, &format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{name}"))?, ""));
    let listed = listed.map(|p| expand_env(p.trim().trim_matches('"'))).filter(|p| Path::new(p).is_file());
    listed.or_else(|| std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(&name)).find(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()))
}

fn is_program(path: &str) -> bool {
    let l = path.to_lowercase();
    [".exe", ".dll", ".com", ".bat", ".cmd"].iter().any(|e| l.ends_with(e))
}

/// 这个文件确实不在了。只认“找不到”：应用执行别名（WindowsApps 里的 wt.exe）打不开但在，没权限看的也不能算；
/// U 盘、网络盘没连上时整个盘都不在，同样不算
pub fn file_gone(path: &str) -> bool {
    let b = path.as_bytes();
    if b.len() < 4 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\' || !Path::new(&path[..3]).exists() {
        return false;
    }
    matches!(std::fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

/// 从命令行里取出真正干活的程序文件。
/// "C:\Program Files\Git\git-bash.exe" "--cd=%v." → C:\Program Files\Git\git-bash.exe
/// rundll32.exe "C:\x\y.dll",Entry → C:\x\y.dll
pub fn file_from_command(cmd: &str) -> Option<String> {
    let cmd = expand_env(cmd.trim());
    if cmd.is_empty() {
        return None;
    }
    let (first, rest) = if let Some(stripped) = cmd.strip_prefix('"') {
        let end = stripped.find('"')?;
        (stripped[..end].to_string(), stripped[end + 1..].trim().to_string())
    } else {
        // 没加引号的带空格路径：逐段拼接，直到拼出一个存在的文件
        let parts: Vec<&str> = cmd.split(' ').collect();
        let mut found = None;
        for n in 1..=parts.len() {
            let cand = parts[..n].join(" ");
            if is_program(&cand) && (Path::new(&cand).exists() || !cand.contains('\\')) {
                found = Some((cand, parts[n..].join(" ")));
                break;
            }
        }
        // 一个存在的都没拼出来，多半是软件已经卸载：拼到第一个像程序文件的地方为止，别只剩 C:\Program
        let guess = || (1..=parts.len()).map(|n| (parts[..n].join(" "), parts[n..].join(" "))).find(|(p, _)| p.contains('\\') && is_program(p));
        found.or_else(guess).unwrap_or_else(|| (parts[0].to_string(), parts[1..].join(" ")))
    };
    let first = resolve_bare(&first);
    let lower = first.to_lowercase();
    if lower.ends_with("rundll32.exe") {
        let arg = rest.trim().trim_start_matches('"');
        let dll = arg.split([',', '"']).next().unwrap_or("").trim();
        if !dll.is_empty() {
            return Some(resolve_bare(dll));
        }
    }
    Some(first)
}

/// CLSID 对应的 DLL 或 EXE
pub fn clsid_server(clsid: &str) -> Option<String> {
    for hive in [Hive::Hkcu, Hive::Hklm] {
        for sub in ["InprocServer32", "LocalServer32"] {
            if let Some(k) = open(hive, &format!(r"Software\Classes\CLSID\{clsid}\{sub}")) {
                if let Some(v) = get_str(&k, "").filter(|s| !s.trim().is_empty()) {
                    return file_from_command(&v);
                }
            }
        }
    }
    None
}

pub fn clsid_name(clsid: &str) -> Option<String> {
    for hive in [Hive::Hkcu, Hive::Hklm] {
        if let Some(k) = open(hive, &format!(r"Software\Classes\CLSID\{clsid}")) {
            if let Some(v) = get_str(&k, "").filter(|s| !s.trim().is_empty()) {
                return Some(v);
            }
        }
    }
    None
}

fn wide(s: &str) -> HSTRING {
    HSTRING::from(s)
}

/// @shell32.dll,-8506 这类间接字符串
pub fn resolve_indirect(s: &str) -> String {
    if !s.starts_with('@') {
        return s.to_string();
    }
    let mut buf = [0u16; 512];
    unsafe {
        if SHLoadIndirectString(&wide(s), &mut buf, None).is_ok() {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            return String::from_utf16_lossy(&buf[..len]);
        }
    }
    String::new()
}

#[derive(Clone, Debug, Default)]
pub struct VersionInfo {
    pub company: String,
    pub product: String,
    pub description: String,
}

pub fn version_info(path: &str) -> Option<VersionInfo> {
    unsafe {
        let name = wide(path);
        let size = GetFileVersionInfoSizeW(&name, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&name, None, size, data.as_mut_ptr() as *mut c_void).ok()?;

        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let mut langs: Vec<(u16, u16)> = Vec::new();
        if VerQueryValueW(data.as_ptr() as *const c_void, &wide(r"\VarFileInfo\Translation"), &mut ptr, &mut len).as_bool() && len >= 4 {
            let words = std::slice::from_raw_parts(ptr as *const u16, (len / 2) as usize);
            for &[lang, codepage] in words.as_chunks::<2>().0 {
                langs.push((lang, codepage));
            }
        }
        langs.extend([(0x0804, 1200), (0x0409, 1200), (0x0409, 1252), (0x0000, 1200)]);

        let query = |lang: (u16, u16), key: &str| -> Option<String> {
            let mut p: *mut c_void = std::ptr::null_mut();
            let mut l = 0u32;
            let sub = format!(r"\StringFileInfo\{:04x}{:04x}\{}", lang.0, lang.1, key);
            if VerQueryValueW(data.as_ptr() as *const c_void, &wide(&sub), &mut p, &mut l).as_bool() && l > 0 {
                let s = std::slice::from_raw_parts(p as *const u16, l as usize);
                let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
                let v = String::from_utf16_lossy(&s[..end]).trim().to_string();
                if !v.is_empty() {
                    return Some(v);
                }
            }
            None
        };
        // 没改掉的模板文字（“TODO: <Company name>”）当作没写
        let get = |key: &str| langs.iter().find_map(|l| query(*l, key)).filter(|v| !is_placeholder(v)).unwrap_or_default();
        Some(VersionInfo { company: get("CompanyName"), product: get("ProductName"), description: get("FileDescription") })
    }
}

/// 去掉商标符号和多余空白
pub fn clean_name(s: &str) -> String {
    let s = s.replace(['®', '™', '©'], "").replace("(R)", "").replace("(TM)", "").replace("(r)", "");
    // 360压缩把控制字符放在键名开头来抢前面的位置
    let s = s.replace(char::is_control, " ");
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 菜单文字里的快捷键标记：“用 Code 打开(&C)” → “用 Code 打开”，“&Open” → “Open”
pub fn clean_label(s: &str) -> String {
    let mut s = s.trim().to_string();
    if let Some(i) = s.rfind("(&") {
        if s.ends_with(')') && s.len() - i <= 5 {
            s.truncate(i);
        }
    }
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.peek() == Some(&'&') {
                out.push('&');
                chars.next();
            }
            continue;
        }
        out.push(c);
    }
    out.trim().to_string()
}

pub fn slug(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

// ------------------------------------------------------------------------------------------
// 图标
// ------------------------------------------------------------------------------------------

/// 解析 "C:\x\y.exe,-101" 这类图标位置
pub fn parse_icon_spec(spec: &str) -> (String, i32) {
    let spec = expand_env(spec.trim().trim_matches('"'));
    if let Some(i) = spec.rfind(',') {
        if let Ok(n) = spec[i + 1..].trim().parse::<i32>() {
            return (spec[..i].trim().trim_matches('"').to_string(), n);
        }
    }
    (spec, 0)
}

type IconCache = HashMap<(String, i32), Option<String>>;
static ICON_CACHE: Mutex<Option<IconCache>> = Mutex::new(None);

/// 取图标并转成 PNG data URL（32px，界面上按 16px 显示，高分屏也清楚）
pub fn icon_data_url(path: &str, index: i32) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    let key = (path.to_lowercase(), index);
    if let Some(hit) = ICON_CACHE.lock().ok()?.get_or_insert_with(HashMap::new).get(&key) {
        return hit.clone();
    }
    let result = unsafe { extract_png(path, index) }.map(|png| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)));
    if let Ok(mut c) = ICON_CACHE.lock() {
        c.get_or_insert_with(HashMap::new).insert(key, result.clone());
    }
    result
}

/// 图标里最大的一张有多大。文件里只有 16px 的一张时，取 32px 的会得到放大后发虚的（Clipchamp 的菜单组件）。读不出来给 None
pub(crate) fn largest_icon(path: &str, index: i32) -> Option<u32> {
    let lower = path.to_lowercase();
    if lower.ends_with(".png") {
        let head = std::fs::read(path).ok()?;
        return Some(u32::from_be_bytes(head.get(16..20)?.try_into().ok()?));
    }
    if lower.ends_with(".ico") {
        return largest_in_group(&std::fs::read(path).ok()?, 16);
    }
    unsafe { largest_in_module(path, index) }
}

/// 图标组的目录：6 字节的头，之后每张图一条，第一个字节是宽度（0 表示 256）。
/// .ico 文件里每条 16 字节，程序资源里 14 字节
fn largest_in_group(dir: &[u8], entry: usize) -> Option<u32> {
    let count = u16::from_le_bytes(dir.get(4..6)?.try_into().ok()?) as usize;
    dir.get(6..)?.chunks_exact(entry).take(count).map(|e| if e[0] == 0 { 256 } else { e[0] as u32 }).max()
}

unsafe fn largest_in_module(path: &str, index: i32) -> Option<u32> {
    use windows::core::{BOOL, PCWSTR};
    use windows::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows::Win32::System::LibraryLoader::{EnumResourceNamesW, FindResourceW, LoadLibraryExW, LoadResource, LockResource, SizeofResource, LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE};
    use windows::Win32::UI::WindowsAndMessaging::RT_GROUP_ICON;

    unsafe fn read(module: HMODULE, name: PCWSTR) -> Option<u32> {
        let found = FindResourceW(Some(module), name, RT_GROUP_ICON);
        if found.is_invalid() {
            return None;
        }
        let size = SizeofResource(Some(module), found) as usize;
        let data = LockResource(LoadResource(Some(module), found).ok()?) as *const u8;
        if data.is_null() {
            return None;
        }
        largest_in_group(std::slice::from_raw_parts(data, size), 14)
    }
    /// 第几个图标组，数到了就读
    struct Nth {
        left: i32,
        side: Option<u32>,
    }
    unsafe extern "system" fn count(module: HMODULE, _: PCWSTR, name: PCWSTR, nth: isize) -> BOOL {
        let nth = &mut *(nth as *mut Nth);
        if nth.left == 0 {
            nth.side = read(module, name);
        }
        nth.left -= 1;
        BOOL(i32::from(nth.left >= 0))
    }

    let module = LoadLibraryExW(&wide(path), None, LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE).ok()?;
    let side = if index < 0 {
        read(module, PCWSTR(index.unsigned_abs() as usize as *const u16))
    } else {
        let mut nth = Nth { left: index, side: None };
        // 数到以后就不往下数了，这时它按“没数完”报错，不用管
        let _ = EnumResourceNamesW(Some(module), RT_GROUP_ICON, Some(count), &mut nth as *mut Nth as isize);
        nth.side
    };
    let _ = FreeLibrary(module);
    side
}

/// 资源管理器给这个对象显示的图标（32px PNG data URL）。
/// by_type：只按扩展名取，不需要真有这个文件（比如 ".docx"）。调用的线程要先初始化 COM
pub fn shell_icon(path: &str, by_type: bool) -> Option<String> {
    let mut info = SHFILEINFOW::default();
    let (attrs, flags) = if by_type {
        (FILE_ATTRIBUTE_NORMAL, SHGFI_FLAGS(SHGFI_ICON.0 | SHGFI_LARGEICON.0 | SHGFI_USEFILEATTRIBUTES.0))
    } else {
        (FILE_FLAGS_AND_ATTRIBUTES(0), SHGFI_FLAGS(SHGFI_ICON.0 | SHGFI_LARGEICON.0))
    };
    let found = unsafe { SHGetFileInfoW(&wide(path), attrs, Some(&mut info as *mut _), std::mem::size_of::<SHFILEINFOW>() as u32, flags) };
    if found == 0 || info.hIcon.is_invalid() {
        return None;
    }
    let png = unsafe { hicon_to_png(info.hIcon) };
    unsafe {
        let _ = DestroyIcon(info.hIcon);
    }
    png.map(|p| png_data_url(&p))
}

pub fn file_data_url(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > 512 * 1024 {
        return None;
    }
    Some(png_data_url(&trimmed(&bytes).unwrap_or(bytes)))
}

/// 应用包的图标四周常留着一圈空白，和别的软件排在一起显得小。空白超过一成就裁掉，仍是正方形；不用裁给 None
fn trimmed(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut px = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut px).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    if info.color_type != png::ColorType::Rgba || w != h || w == 0 {
        return None;
    }
    let shown = |x: usize, y: usize| px[(y * w + x) * 4 + 3] > 16;
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    for y in 0..h {
        for x in (0..w).filter(|&x| shown(x, y)) {
            (left, right, top, bottom) = (left.min(x), right.max(x), top.min(y), bottom.max(y));
        }
    }
    if left > right {
        return None;
    }
    let side = (right - left + 1).max(bottom - top + 1);
    if side * 10 >= w * 9 {
        return None;
    }
    // 居中放进边长为 side 的方框，超出原图的地方留空
    let (x0, y0) = ((left + right + 1) as isize / 2 - side as isize / 2, (top + bottom + 1) as isize / 2 - side as isize / 2);
    let mut out = vec![0u8; side * side * 4];
    for y in 0..side {
        for x in 0..side {
            let (sx, sy) = (x0 + x as isize, y0 + y as isize);
            if (0..w as isize).contains(&sx) && (0..h as isize).contains(&sy) {
                let (from, to) = ((sy as usize * w + sx as usize) * 4, (y * side + x) * 4);
                out[to..to + 4].copy_from_slice(&px[from..from + 4]);
            }
        }
    }
    encode_png(side as i32, side as i32, &out)
}

unsafe fn extract_png(path: &str, index: i32) -> Option<Vec<u8>> {
    let mut large = HICON::default();
    if SHDefExtractIconW(&wide(path), index, 0, Some(&mut large), None, 32).is_err() || large.is_invalid() {
        return None;
    }
    let png = hicon_to_png(large);
    let _ = DestroyIcon(large);
    png
}

unsafe fn bitmap_pixels(dc: HDC, bmp: HBITMAP) -> Option<(i32, i32, Vec<u8>)> {
    let mut bm = BITMAP::default();
    if GetObjectW(bmp.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut c_void)) == 0 {
        return None;
    }
    let (w, h) = (bm.bmWidth, bm.bmHeight);
    if w <= 0 || h <= 0 || w > 256 || h > 256 {
        return None;
    }
    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut buf = vec![0u8; (w * h * 4) as usize];
    if GetDIBits(dc, bmp, 0, h as u32, Some(buf.as_mut_ptr() as *mut c_void), &mut bi, DIB_RGB_COLORS) == 0 {
        return None;
    }
    Some((w, h, buf))
}

pub(crate) fn png_data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))
}

pub(crate) unsafe fn hicon_to_png(icon: HICON) -> Option<Vec<u8>> {
    let mut ii = ICONINFO::default();
    GetIconInfo(icon, &mut ii).ok()?;
    let dc = CreateCompatibleDC(None);
    let color = if ii.hbmColor.is_invalid() { None } else { bitmap_pixels(dc, ii.hbmColor) };
    let mask = if ii.hbmMask.is_invalid() { None } else { bitmap_pixels(dc, ii.hbmMask) };
    let _ = DeleteDC(dc);
    if !ii.hbmColor.is_invalid() {
        let _ = DeleteObject(ii.hbmColor.into());
    }
    if !ii.hbmMask.is_invalid() {
        let _ = DeleteObject(ii.hbmMask.into());
    }
    let (w, h, mut px) = color?;

    // BGRA → RGBA；老图标没有 alpha 通道时用掩码补
    let has_alpha = px.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    for (i, p) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        p.swap(0, 2);
        if !has_alpha {
            let transparent = mask.as_ref().map(|(_, _, m)| m.get(i * 4).copied().unwrap_or(0) != 0).unwrap_or(false);
            p[3] = if transparent { 0 } else { 255 };
        }
    }

    encode_png(w, h, &px)
}

/// 菜单项的位图转成 PNG。Vista 以后菜单里的图标是 32 位、颜色预先乘过透明度的；
/// 没有透明度的老位图，把和边角同色、连着边的那一片当成底色去掉
pub(crate) unsafe fn menu_bitmap_png(bmp: HBITMAP) -> Option<Vec<u8>> {
    let dc = CreateCompatibleDC(None);
    let pixels = bitmap_pixels(dc, bmp);
    let _ = DeleteDC(dc);
    let (w, h, mut px) = pixels?;
    if !px.as_chunks::<4>().0.iter().any(|p| p[3] != 0) {
        cut_backdrop(&mut px, w as usize, h as usize);
        // 单色的勾、点（扩展拿它们当选中标记）不是图标
        let mut shown = px.as_chunks::<4>().0.iter().filter(|p| p[3] != 0).map(|p| [p[0], p[1], p[2]]);
        let first = shown.next()?;
        if shown.all(|p| p == first) {
            return None;
        }
    }
    for p in px.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        let a = p[3] as u32;
        for c in &mut p[..3] {
            *c = (*c as u32 * 255).checked_div(a).unwrap_or(0).min(255) as u8;
        }
    }
    encode_png(w, h, &px)
}

/// 没有透明度的图：四个角同色时，从边上往里把连着的这种颜色变透明，其余的都不透明
fn cut_backdrop(px: &mut [u8], w: usize, h: usize) {
    let px = px.as_chunks_mut::<4>().0;
    for p in px.iter_mut() {
        p[3] = 255;
    }
    let back = px[0];
    if [w - 1, (h - 1) * w, h * w - 1].iter().any(|&i| px[i] != back) {
        return;
    }
    let mut todo: Vec<usize> = (0..w).flat_map(|x| [x, (h - 1) * w + x]).chain((0..h).flat_map(|y| [y * w, y * w + w - 1])).collect();
    while let Some(i) = todo.pop() {
        if px[i] != back {
            continue;
        }
        px[i] = [0; 4];
        let x = i % w;
        todo.extend([(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), i.checked_sub(w), (i + w < w * h).then_some(i + w)].into_iter().flatten());
    }
}

fn encode_png(w: i32, h: i32, px: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().ok()?;
        wr.write_image_data(px).ok()?;
    }
    Some(out)
}

// ------------------------------------------------------------------------------------------
// 来源软件
// ------------------------------------------------------------------------------------------

static SOURCE_CACHE: Mutex<Option<HashMap<String, Source>>> = Mutex::new(None);

/// 根据程序文件判断这一项是哪个软件加的
pub fn source_for_file(file: Option<&str>) -> Source {
    let Some(file) = file.filter(|f| !f.is_empty()) else {
        return Source::unknown();
    };
    let found = search_program(file);
    let file = found.as_deref().unwrap_or(file);
    let key = file.to_lowercase();
    if let Some(s) = SOURCE_CACHE.lock().ok().and_then(|mut c| c.get_or_insert_with(HashMap::new).get(&key).cloned()) {
        return s;
    }
    let s = compute_source(file);
    if let Ok(mut c) = SOURCE_CACHE.lock() {
        c.get_or_insert_with(HashMap::new).insert(key, s.clone());
    }
    s
}

fn compute_source(file: &str) -> Source {
    let lower = file.to_lowercase();
    let info = version_info(file).unwrap_or_default();
    // 显卡、声卡驱动也会把 DLL 装进 System32（比如 NVIDIA 的右键扩展），看出品公司再定是不是系统自带
    if is_system_path(file) && by_microsoft(&info.company) {
        return Source::windows();
    }
    if !Path::new(file).exists() {
        return Source::unknown();
    }
    let company = clean_name(&info.company);
    let mut product = clean_app_name(&clean_name(&info.product));
    // Defender 和系统组件的产品名写的都是“Microsoft Windows Operating System”
    let windows = ["windows operating system", "windows 操作系统"].iter().any(|w| product.to_lowercase().contains(w));
    if lower.contains(r"\windows defender\") {
        product = "Microsoft Defender".into();
    } else if windows {
        product = clean_name(&info.description);
    }
    let nameless = product.is_empty() || is_code_name(&product, file);
    let app = installed_app_for(file, &product).or_else(|| only_app_by(&company).filter(|_| nameless));
    // 菜单组件旁边的程序。系统文件夹里什么程序都有，不看
    let component = lower.ends_with(".dll") && !is_system_path(file);
    let registered = app.as_ref().map(|a| Registered { name: a.name.clone(), icon: a.icon.clone().or_else(|| main_program_of(a).filter(|_| component)).unwrap_or_default() });
    let nearby = if component { Path::new(file).parent().map(programs_near).unwrap_or_default() } else { vec![] };
    let Identity { mut name, icons } = identify(&Facts { file, company: &company, product: &product, description: &clean_name(&info.description), registered: registered.as_ref(), nearby: &nearby });
    if name.is_empty() {
        name = "未知来源".into();
    }
    let icon = icons.iter().find_map(|spec| {
        let (path, index) = parse_icon_spec(spec);
        icon_data_url(&path, index)
    });
    // 文件里没写出品公司（或只写了模板文字）时，用数字签名里的签名者，比如元宝的扩展 → Tencent Technology (Shenzhen) Company Limited；
    // 没有签名再用“已安装的应用”里登记的发布者
    let mut publisher = maker(&company);
    // 公司写成网址的多是个人做的开源软件，证书上是证书商给的名字，登记的更像样
    if publisher.is_empty() && !company.is_empty() {
        publisher = app.as_ref().map(|a| a.publisher.clone()).unwrap_or_default();
    }
    if publisher.is_empty() {
        publisher = signer_name(file).map(|s| maker(&clean_name(&s))).filter(|s| !is_placeholder(s)).unwrap_or_default();
    }
    if publisher.is_empty() {
        publisher = app.map(|a| a.publisher).unwrap_or_default();
    }
    Source { id: slug(&name), name, publisher, icon, system: false }
}

/// 系统“已安装的应用”（控制面板里能卸载的那些）里登记的一个软件
#[derive(Clone)]
struct InstalledApp {
    name: String,
    publisher: String,
    icon: Option<String>,
    /// 它的文件夹：安装位置、图标所在的文件夹、卸载程序所在的文件夹（小写，结尾不带 \）
    dirs: Vec<String>,
}

static INSTALLED: Mutex<Option<Vec<InstalledApp>>> = Mutex::new(None);

/// 读一次“已安装的应用”，只读注册表
fn installed_apps() -> Vec<InstalledApp> {
    if let Some(v) = INSTALLED.lock().ok().and_then(|c| c.clone()) {
        return v;
    }
    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    const UNINSTALL32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
    let mut apps = Vec::new();
    for (hive, path) in [(Hive::Hkcu, UNINSTALL), (Hive::Hklm, UNINSTALL), (Hive::Hklm, UNINSTALL32)] {
        let Some(list) = open(hive, path) else {
            continue;
        };
        for sub in list.enum_keys().flatten() {
            let Some(k) = open(hive, &format!(r"{path}\{sub}")) else {
                continue;
            };
            // 系统更新补丁挂在别的软件下面（ParentKeyName），不算
            if get_str(&k, "ParentKeyName").is_some() {
                continue;
            }
            let name = clean_app_name(&clean_name(&get_str(&k, "DisplayName").unwrap_or_default()));
            if name.is_empty() || is_placeholder(&name) {
                continue;
            }
            let icon = get_str(&k, "DisplayIcon").map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            let mut dirs: Vec<String> = Vec::new();
            let mut add = |d: &str| {
                let d = expand_env(d.trim().trim_matches('"')).trim_end_matches('\\').to_lowercase();
                // 卸载命令是 System32 里的工具（兼容性补丁用 sdbinst.exe）时，那不是它的安装文件夹
                if d.contains('\\') && !dirs.contains(&d) && !is_system_path(&d) {
                    dirs.push(d);
                }
            };
            if let Some(l) = get_str(&k, "InstallLocation") {
                add(&l);
            }
            if let Some(i) = &icon {
                if let Some(d) = parent_dir(&parse_icon_spec(i).0) {
                    add(d);
                }
            }
            if let Some(u) = get_str(&k, "UninstallString") {
                if let Some(d) = program_in_command(&u).and_then(parent_dir) {
                    add(d);
                }
            }
            let publisher = clean_name(&get_str(&k, "Publisher").unwrap_or_default());
            let publisher = if is_placeholder(&publisher) { String::new() } else { publisher };
            apps.push(InstalledApp { name, publisher, icon, dirs });
        }
    }
    if let Ok(mut c) = INSTALLED.lock() {
        *c = Some(apps.clone());
    }
    apps
}

/// Program Files、AppData 这类大家共用的文件夹：软件登记的安装位置是它们时，不能拿来认文件
fn shared_dirs() -> Vec<String> {
    let mut out: Vec<String> = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "CommonProgramFiles", "CommonProgramFiles(x86)", "ProgramData", "LOCALAPPDATA", "APPDATA", "USERPROFILE", "SystemRoot", "TEMP"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .map(|d| d.trim_end_matches('\\').to_lowercase())
        .collect();
    if let Ok(l) = std::env::var("LOCALAPPDATA") {
        out.push(format!(r"{}\programs", l.trim_end_matches('\\').to_lowercase()));
    }
    out
}

/// 组件放在公用的文件夹里（迅雷的在 Common Files\Thunder Network\addins），又没写是哪个软件的：
/// 这家公司只装了一个软件时，就是它；装了几个就不猜
fn only_app_by(company: &str) -> Option<InstalledApp> {
    let apps = installed_apps();
    let mut ours = apps.iter().filter(|a| related(&a.publisher, company));
    let first = ours.next()?;
    ours.all(|a| a.name == first.name).then(|| first.clone())
}

/// 登记时没写图标的软件，到它的安装文件夹和下一级里找以软件名命名的程序
/// （Acrobat 的在 Acrobat DC\Acrobat\Acrobat.exe，菜单组件在旁边的另一个文件夹里）
fn main_program_of(app: &InstalledApp) -> Option<String> {
    let shared = shared_dirs();
    let entries = |d: &Path| std::fs::read_dir(d).map(|e| e.flatten().map(|e| e.path()).take(200).collect::<Vec<_>>()).unwrap_or_default();
    let ours = |p: &PathBuf| {
        let path = p.to_string_lossy().into_owned();
        path.to_lowercase().ends_with(".exe") && Program { path, product: String::new(), company: app.publisher.clone() }.named_after(&app.name)
    };
    for dir in app.dirs.iter().filter(|d| !shared.contains(d)) {
        let top = entries(Path::new(dir));
        let found = top.iter().find(|p| ours(p)).cloned();
        if let Some(p) = found.or_else(|| top.iter().filter(|p| p.is_dir()).take(40).flat_map(|d| entries(d)).find(|p| ours(p))) {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    None
}

/// 这个文件属于“已安装的应用”里的哪个软件：
/// 先看它是不是装在某个软件的文件夹里；再看它所在的文件夹和哪个软件的安装文件夹同名
/// （夸克的扩展在 AppData\…\Common\Quark，夸克本身装在 D:\Program Files\Quark）。认不出、或者有几个都像，就不猜
fn installed_app_for(file: &str, product: &str) -> Option<InstalledApp> {
    let apps = installed_apps();
    let shared = shared_dirs();
    let usable = |d: &&String| !shared.contains(*d);
    let lower = file.to_lowercase();
    let inside = apps
        .iter()
        .flat_map(|a| a.dirs.iter().filter(usable).map(move |d| (a, d)))
        .filter(|(_, d)| lower.starts_with(&format!(r"{d}\")))
        // 一个文件夹里可能登记着两个（OneDrive 的文件夹里还有“照片”），名字对得上的优先，再看哪个文件夹更靠里
        .max_by_key(|(a, d)| (related(&a.name, product), a.icon.is_some(), d.len()));
    if let Some((a, _)) = inside {
        return Some(a.clone());
    }
    let words = folder_words(meaningful_leaf(parent_dir(file)?)?);
    let same: Vec<&InstalledApp> = apps
        .iter()
        .filter(|a| a.dirs.iter().filter(usable).any(|d| meaningful_leaf(d).and_then(app_key).is_some_and(|k| words.contains(&k))))
        .collect();
    let first = *same.first()?;
    same.iter().all(|a| a.name == first.name).then(|| first.clone())
}

/// 文件 Authenticode 数字签名里签名者证书的名字。没签名、签名读不出来就是 None。
/// 只读签名里带的证书，不联网、不校验证书链：这里只是拿来显示是谁发布的。
pub fn signer_name(path: &str) -> Option<String> {
    use windows::Win32::Security::Cryptography::{
        CertCloseStore, CertFindCertificateInStore, CertFreeCertificateContext, CertGetNameStringW, CryptMsgClose, CryptMsgGetParam, CryptQueryObject,
        CERT_FIND_SUBJECT_CERT, CERT_INFO, CERT_NAME_SIMPLE_DISPLAY_TYPE, CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED, CERT_QUERY_ENCODING_TYPE,
        CERT_QUERY_FORMAT_FLAG_BINARY, CERT_QUERY_OBJECT_FILE, CMSG_SIGNER_INFO, CMSG_SIGNER_INFO_PARAM, HCERTSTORE,
    };
    let name = wide(path);
    let mut encoding = CERT_QUERY_ENCODING_TYPE::default();
    let mut store = HCERTSTORE::default();
    let mut msg: *mut c_void = std::ptr::null_mut();
    unsafe {
        CryptQueryObject(
            CERT_QUERY_OBJECT_FILE,
            name.as_ptr() as *const c_void,
            CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED,
            CERT_QUERY_FORMAT_FLAG_BINARY,
            0,
            Some(&mut encoding as *mut _),
            None,
            None,
            Some(&mut store as *mut _),
            Some(&mut msg as *mut _),
            None,
        )
        .ok()?;
        let found = (|| {
            // 先取签名者信息（颁发者 + 序列号），再到签名带的证书里找那一张
            let mut size = 0u32;
            CryptMsgGetParam(msg, CMSG_SIGNER_INFO_PARAM, 0, None, &mut size).ok()?;
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            CryptMsgGetParam(msg, CMSG_SIGNER_INFO_PARAM, 0, Some(buf.as_mut_ptr() as *mut c_void), &mut size).ok()?;
            let signer = &*(buf.as_ptr() as *const CMSG_SIGNER_INFO);
            let want = CERT_INFO { Issuer: signer.Issuer, SerialNumber: signer.SerialNumber, ..Default::default() };
            let cert = CertFindCertificateInStore(store, encoding, 0, CERT_FIND_SUBJECT_CERT, Some(&want as *const CERT_INFO as *const c_void), None);
            if cert.is_null() {
                return None;
            }
            let mut text = [0u16; 256];
            let n = CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, Some(&mut text[..])) as usize;
            let _ = CertFreeCertificateContext(Some(cert as *const _));
            let len = text[..n.min(text.len())].iter().position(|&c| c == 0).unwrap_or(n.min(text.len()));
            let s = String::from_utf16_lossy(&text[..len]).trim().to_string();
            (!s.is_empty()).then_some(s)
        })();
        let _ = CryptMsgClose(Some(msg as *const c_void));
        let _ = CertCloseStore(Some(store), 0);
        found
    }
}

/// 没写出品公司的系统文件也算微软的
fn by_microsoft(company: &str) -> bool {
    let c = company.trim().to_lowercase();
    c.is_empty() || c.contains("microsoft")
}

static NEARBY: Mutex<Option<HashMap<PathBuf, Vec<Program>>>> = Mutex::new(None);

/// 一个文件夹和它的上一级里的程序（.exe），连同它们写的产品名和公司。同一个软件的几个组件会反复问，记下来
pub(crate) fn programs_near(dir: &Path) -> Vec<Program> {
    if let Some(v) = NEARBY.lock().ok().and_then(|mut c| c.get_or_insert_with(HashMap::new).get(dir).cloned()) {
        return v;
    }
    let mut out = Vec::new();
    for d in [Some(dir), dir.parent()].into_iter().flatten() {
        let Ok(entries) = std::fs::read_dir(d) else {
            continue;
        };
        let mut exes: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"))).take(40).collect();
        exes.sort();
        out.extend(exes.into_iter().map(|p| {
            let path = p.to_string_lossy().into_owned();
            let v = version_info(&path).unwrap_or_default();
            Program { path, product: clean_app_name(&clean_name(&v.product)), company: clean_name(&v.company) }
        }));
    }
    if let Ok(mut c) = NEARBY.lock() {
        c.get_or_insert_with(HashMap::new).insert(dir.to_path_buf(), out.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unquoted_path_of_an_uninstalled_program_is_kept_whole() {
        let gone = r"C:\Program Files\Tidyclick Test Gone\old app.exe";
        assert_eq!(file_from_command(&format!("{gone} /open %1")).as_deref(), Some(gone));
        assert_eq!(file_from_command(r"C:\Program Files\Tidyclick Test Gone\ext.dll").as_deref(), Some(r"C:\Program Files\Tidyclick Test Gone\ext.dll"));
    }

    #[test]
    fn empty_margins_of_package_icons_are_cut() {
        // 50×50 的图里，中间偏左上 20×10 的一块
        let mut px = vec![0u8; 50 * 50 * 4];
        for y in 10..20 {
            for x in 5..25 {
                px[(y * 50 + x) * 4..][..4].copy_from_slice(&[200, 30, 30, 255]);
            }
        }
        let cut = trimmed(&encode_png(50, 50, &px).unwrap()).unwrap();
        let mut r = png::Decoder::new(std::io::Cursor::new(&cut)).read_info().unwrap();
        let mut out = vec![0; r.output_buffer_size().unwrap()];
        r.next_frame(&mut out).unwrap();
        assert_eq!((r.info().width, r.info().height), (20, 20));
        assert_eq!(out.as_chunks::<4>().0.iter().filter(|p| p[3] != 0).count(), 20 * 10);
        // 没什么空白的不动，不是图片的也不动
        assert!(trimmed(&cut).is_none());
        assert!(trimmed(b"not a png").is_none());
    }

    #[test]
    fn the_largest_picture_of_an_icon_is_found() {
        // 两张：16 和 256（写成 0）
        let ico = [&[0u8, 0, 1, 0, 2, 0][..], &[16; 16], &[0; 16]].concat();
        assert_eq!(largest_in_group(&ico, 16), Some(256));
        assert_eq!(largest_in_group(&ico[..22], 16), Some(16));
        assert_eq!(largest_in_group(b"MZ", 16), None);
        // 真实的程序：按次序和按编号都读得到；没装 7-Zip 的机器上跳过
        let zip = r"C:\Program Files\7-Zip\7zFM.exe";
        if Path::new(zip).exists() {
            assert!(largest_icon(zip, 0).is_some_and(|s| s >= 32), "{:?}", largest_icon(zip, 0));
            assert_eq!(largest_icon(zip, -1), largest_icon(zip, 0));
            assert_eq!(largest_icon(zip, 9999), None);
        }
    }

    #[test]
    fn the_backdrop_of_old_menu_bitmaps_is_cut() {
        // 5×5 白底，中间一个红框，框里还是白的
        let (white, red) = ([255, 255, 255, 0], [40, 40, 200, 0]);
        let mut px: Vec<u8> = (0..25).flat_map(|i| if (1..4).contains(&(i % 5)) && (1..4).contains(&(i / 5)) && i != 12 { red } else { white }).collect();
        cut_backdrop(&mut px, 5, 5);
        let alpha = |i: usize| px[i * 4 + 3];
        assert_eq!((alpha(0), alpha(6), alpha(12), alpha(24)), (0, 255, 255, 0));
        // 四角颜色不一样的是整张图，不动
        let mut photo: Vec<u8> = (0..16u8).flat_map(|i| [i, i, i, 0]).collect();
        cut_backdrop(&mut photo, 4, 4);
        assert!(photo.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    }

    /// 菜单组件在子文件夹里、旁边排第一的是别的小程序时（Bandizip），图标要取上一级的主程序。
    /// 拿真实的 7-Zip 文件摆出同样的结构；没装 7-Zip 的机器上跳过
    #[test]
    fn a_menu_component_shows_the_icon_of_the_main_program() {
        let seven = Path::new(r"C:\Program Files\7-Zip");
        if !seven.join("7-zip.dll").is_file() || !seven.join("7zFM.exe").is_file() {
            eprintln!("7-Zip is not installed, skipped");
            return;
        }
        let dir = std::env::temp_dir().join(format!("tidyclick-icon-{}", std::process::id()));
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        for (from, to) in [("7-zip.dll", data.join("menu.dll")), ("7zG.exe", data.join("Aaa.exe")), ("7zFM.exe", dir.join("7-Zip.exe"))] {
            std::fs::copy(seven.join(from), to).unwrap();
        }
        let source = source_for_file(Some(&data.join("menu.dll").to_string_lossy()));
        let main = icon_data_url(&dir.join("7-Zip.exe").to_string_lossy(), 0);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(source.name, "7-Zip");
        assert!(main.is_some());
        assert!(source.icon == main, "took the icon of another program");
    }

    #[test]
    fn only_a_missing_file_on_a_present_drive_counts_as_gone() {
        let explorer = format!(r"{}\explorer.exe", system_root());
        assert!(!file_gone(&explorer));
        assert!(file_gone(r"C:\Program Files\Tidyclick Test Gone\old app.exe"));
        // 没有盘符的裸文件名、网络路径、CLSID 都不判断
        assert!(!file_gone("nowhere.exe"));
        assert!(!file_gone(r"\\server\share\x.dll"));
        assert!(!file_gone("{00000000-0000-0000-0000-000000000000}"));
    }
}
