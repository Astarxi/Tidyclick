//! Win11 右键菜单里 Windows 自己那些行的图标。
//!
//! 图标是资源管理器放在系统文件夹里的 SVG，深色、浅色各一套，扫描时从用户自己的电脑上读。
//! 不打包进程序：那是微软的素材，而且每个 Windows 版本画得不完全一样。读不到时（Win10、以后换了地方）界面用自己画的。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{AssocQueryStringW, ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR, ASSOCSTR_APPICONREFERENCE, ASSOCSTR_EXECUTABLE};

use crate::model::{MenuIcon, Scene};
use crate::win::{fileinfo, packaged};

/// 预览里的名字（previewModel.ts 的 native）和文件名。同一个名字写了几个文件时，用先找到的。previewModel.test.ts 会核对两边是不是对得上
const FILES: &[(&str, &str)] = &[
    ("cut", "windows.cut"),
    ("copy", "windows.copy"),
    ("rename", "windows.rename"),
    ("share", "Windows.ModernShare"),
    ("delete", "windows.ribbondelete"),
    ("openwith", "windows.openwith"),
    ("newtab", "windows.opennewtab"),
    ("newwin", "windows.opennewwindow"),
    ("pin", "windows.pintohome"),
    ("pinstart", "PinToStartScreen"),
    ("favorite", "windows.pintohomefile"),
    // 早一点的 24H2 里没有上面那个文件，同一颗星叫这个
    ("favorite", "windows.quickaccess"),
    ("ai", "windows.aiactions"),
    ("phone", "windows.sendtomyphone"),
    ("wall", "windows.setdesktopwallpaper"),
    ("rotate", "windows.rotate90"),
    ("rotateLeft", "windows.rotate270"),
    ("zip", "Windows.Zip.Action"),
    ("copypath", "windows.copyaspath"),
    ("props", "windows.properties"),
    ("format", "windows.diskformat"),
    ("bitlocker", "encrypt-bde-elev"),
    ("view", "View"),
    ("sort", "SortBy"),
    ("refresh", "windows.refresh"),
    ("new", "windows.newitem"),
    ("display", "DisplaySettings"),
    ("personalize", "Personalize"),
    ("large", "windows.iconsize.large"),
    ("medium", "windows.iconsize.medium"),
    ("small", "windows.iconsize.smallicon"),
    ("autoArrange", "windows.autoarrange"),
    ("snapGrid", "windows.aligngrid"),
    ("desktopIcons", "windows.showdesktop"),
    ("apps", "windows.extensionsflyout"),
    ("customize", "windows.customizemenu"),
    ("more", "expandtoclassic"),
];

/// 一个图标文件最多这么大，再大就不是我们要的那种小图标了
const MAX_BYTES: usize = 64 * 1024;

/// 读得到的图标。深浅两份都有才算，不然换主题时会一会儿是 Windows 的、一会儿是自己画的
pub fn menu_icons() -> BTreeMap<String, MenuIcon> {
    let dirs = icon_dirs();
    let find = |theme: &str, file: &str| dirs.iter().find_map(|d| svg_data_url(&d.join(theme).join(format!("{file}.svg"))));
    let mut icons = BTreeMap::new();
    for (name, file) in FILES {
        if icons.contains_key(*name) {
            continue;
        }
        if let (Some(light), Some(dark)) = (find("theme-light", file), find("theme-dark", file)) {
            icons.insert(name.to_string(), MenuIcon { light, dark });
        }
    }
    icons
}

/// 资源管理器的界面组件换过几次包：先在 Client.CBS，后来是 Client.Core，25H2 是 Client.FileExp。
/// 所以不认包名，哪个包里有这个文件夹就用哪个；同时有几个时，按包名倒着排正好是新的在前
fn icon_dirs() -> Vec<PathBuf> {
    let apps = Path::new(&fileinfo::system_root()).join("SystemApps");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(apps)
        .map(|entries| entries.flatten().map(|e| e.path().join(r"FileExplorerExtensions\Assets\images\contrast-standard")).filter(|d| d.is_dir()).collect())
        .unwrap_or_default();
    dirs.sort();
    dirs.reverse();
    dirs
}

fn svg_data_url(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > MAX_BYTES || !bytes.windows(4).any(|w| w == b"<svg") {
        return None;
    }
    Some(format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// “打开”那一行的图标：默认打开它的那个软件的，读不到图标时为 None。
/// 没有软件能打开的位置不在里面，真的菜单上那时也没有“打开”，第一行就是“打开方式”
pub fn open_icons() -> BTreeMap<Scene, Option<String>> {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let mut icons: BTreeMap<Scene, Option<String>> = [(Scene::File, ".docx"), (Scene::Image, ".png")].into_iter().filter_map(|(scene, ext)| Some((scene, opener_icon(ext)?))).collect();
    // 文件夹和磁盘平时由资源管理器打开，登记里没有它的 exe；换成别的文件管理器后才有
    let explorer = || fileinfo::icon_data_url(&format!(r"{}\explorer.exe", fileinfo::system_root()), 0);
    for (scene, class) in [(Scene::Folder, "Directory"), (Scene::Drive, "Drive")] {
        icons.insert(scene, opener_icon(class).flatten().or_else(explorer));
    }
    unsafe { CoUninitialize() };
    icons
}

/// 外层 None：没有软件能打开它；里层 None：有，但读不到图标
pub fn opener_icon(class: &str) -> Option<Option<String>> {
    // 有的应用给的是包里图片的地址（@{包名?ms-resource://…}），有的直接给 exe
    if let Some(spec) = assoc(class, ASSOCSTR_APPICONREFERENCE) {
        let icon = if spec.starts_with('@') {
            packaged_image(&fileinfo::resolve_indirect(&spec))
        } else {
            let (path, index) = fileinfo::parse_icon_spec(&spec);
            fileinfo::icon_data_url(&path, index)
        };
        if icon.is_some() {
            return Some(icon);
        }
    }
    assoc(class, ASSOCSTR_EXECUTABLE).map(|exe| fileinfo::icon_data_url(&exe, 0))
}

/// 给的可能是带底板的那张（NotepadAppList.scale-100.png），同名的里面有更合适的
fn packaged_image(path: &str) -> Option<String> {
    let image = Path::new(path);
    if !image.extension()?.eq_ignore_ascii_case("png") {
        return None;
    }
    let stem = image.file_name()?.to_string_lossy().split('.').next()?.to_string();
    let best = packaged::find_logo(image.parent()?, &format!("{stem}.png")).unwrap_or_else(|| image.to_path_buf());
    fileinfo::file_data_url(&best)
}

/// 没有登记打开方式时，Windows 平常会给“选择打开方式”那个窗口；IGNOREUNKNOWN 让它直接说没有
fn assoc(class: &str, what: ASSOCSTR) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe { AssocQueryStringW(ASSOCF_INIT_IGNOREUNKNOWN, what, &HSTRING::from(class), w!("open"), Some(PWSTR(buf.as_mut_ptr())), &mut len) }.is_ok();
    let text = unsafe { PCWSTR(buf.as_ptr()).to_string() }.unwrap_or_default();
    (ok && !text.is_empty()).then_some(text)
}
