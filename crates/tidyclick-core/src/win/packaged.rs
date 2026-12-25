//! 扫描 Win11 新菜单：应用包清单里声明的 desktop4:FileExplorerContextMenus。
//! 包的安装位置从当前用户的 AppModel 仓库读，不需要 WinRT。
//! 带外部位置的包（稀疏包：VS Code、PowerToys、QQ、Bandizip 等给传统程序加的 Win11 菜单）
//! 程序文件在外部位置，清单却留在 WindowsApps 里，两处都要找。
//! 菜单上显示的标题要启动对应程序的组件去问，问到的存进 titles.json，之后只对新出现的项再问。
//! 有的组件会在右键时自己把菜单项藏起来（PowerToys 里关掉的功能、只对图片出现的 PixPin），
//! 所以每次扫描都拿示例文件问一遍“现在显不显示”，这个不存。

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use quick_xml::events::Event;
use quick_xml::Reader;
use windows::core::HSTRING;
use windows::Win32::System::Com::{CLSIDFromString, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx, CLSCTX, CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED};
use windows::Win32::UI::Shell::{IExplorerCommand, IShellItem, IShellItemArray, SHCreateItemFromParsingName, SHCreateShellItemArrayFromShellItem};

use crate::classic::names_sample;
use crate::engine::{blocked_by_other, is_disabled, BLOCKED};
use crate::history::now_ms;
use crate::lang::local;
use crate::model::{ItemKind, Layer, MenuItem, Scene, Source, Target};
use crate::names::component_subject;
use crate::ops::{Hive, Registry};
use crate::win::fileinfo::{clean_label, file_data_url, icon_data_url, is_system_path, largest_icon, parse_icon_spec, resolve_indirect, slug, source_for_file};
use crate::win::reg::{get_str, open};

const REPO: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
const APPX: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Appx";

/// 应用包装在哪，一般是 C:\Program Files\WindowsApps
fn windows_apps_root() -> Option<PathBuf> {
    open(Hive::Hklm, APPX)
        .and_then(|k| get_str(&k, "PackageRoot"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("ProgramW6432").or_else(|| std::env::var_os("ProgramFiles")).map(|p| PathBuf::from(p).join("WindowsApps")))
}

/// 清单可能在的位置，按顺序找。
/// root 是仓库里的 PackageRootFolder：普通的包就是安装目录，清单在里面；
/// 带外部位置的包这里是外部位置，清单在 WindowsApps 下以包全名命名的文件夹里
fn manifest_candidates(root: &Path, apps_root: Option<&Path>, full_name: &str) -> Vec<PathBuf> {
    let mut out = vec![root.join("AppxManifest.xml")];
    let plain = !full_name.is_empty() && full_name != "." && full_name != ".." && !full_name.contains(['\\', '/', ':']);
    if let Some(apps) = apps_root.filter(|_| plain) {
        out.push(apps.join(full_name).join("AppxManifest.xml"));
    }
    out
}

#[derive(Default, Debug)]
struct Manifest {
    name: String,
    display_name: String,
    /// 里面第一个应用的名字
    app_name: String,
    publisher: String,
    logo: String,
    /// 任务栏上的应用图标（Square44x44Logo），四周不留白，比 logo（商店里的图标）清楚
    tile: String,
    /// (ItemType, Verb Id, Clsid)
    verbs: Vec<(String, String, String)>,
    /// CLSID → 程序路径
    classes: HashMap<String, String>,
    /// 应用包自带的“新建”项（uap4:ShellNewFileName）
    shell_new: Vec<PackagedNew>,
    /// 每个 FileTypeAssociation 的显示名和图标，按出现顺序
    ftas: Vec<(String, String)>,
}

/// 清单里 <uap:FileType uap4:ShellNewFileName="Assets\NewTextDocument.txt" uap4:ShellNewDisplayName="ms-resource:…">.txt</uap:FileType>
#[derive(Default, Debug, PartialEq)]
struct PackagedNew {
    ext: String,
    /// 新建时复制的模板文件，相对包目录
    file: String,
    display: String,
    /// 所在 FileTypeAssociation 的序号（Manifest::ftas）
    fta: Option<usize>,
}

/// 读清单时的位置信息
#[derive(Default)]
struct ParseState {
    item_type: String,
    /// 当前在哪个 FileTypeAssociation 里
    fta: Option<usize>,
    /// 刚读到带 ShellNewFileName 的 FileType，等它的文字（扩展名）
    shell_new: Option<(String, String)>,
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn attr(e: &quick_xml::events::BytesStart, key: &str) -> Option<String> {
    e.attributes().flatten().find(|a| a.key.local_name().as_ref() == key).map(|a| unescape(&a.value))
}

fn parse_manifest(xml: &str) -> Manifest {
    let mut m = Manifest::default();
    let mut r = Reader::from_str(xml);
    r.config_mut().trim_text(true);
    let mut stack: Vec<String> = Vec::new();
    let mut st = ParseState::default();

    // open：是 <x> 而不是 <x/>，后面还有子元素或文字
    let handle = |e: &quick_xml::events::BytesStart, stack: &[String], m: &mut Manifest, st: &mut ParseState, open: bool| {
        let in_menus = stack.iter().any(|s| s == "FileExplorerContextMenus");
        match e.local_name().as_ref() {
            "Identity" if m.name.is_empty() => m.name = attr(e, "Name").unwrap_or_default(),
            "VisualElements" if m.tile.is_empty() => {
                m.tile = attr(e, "Square44x44Logo").unwrap_or_default();
                m.app_name = attr(e, "DisplayName").unwrap_or_default();
            }
            "ItemType" if in_menus => st.item_type = attr(e, "Type").unwrap_or_default(),
            "Verb" if in_menus => {
                if let (Some(id), Some(clsid)) = (attr(e, "Id"), attr(e, "Clsid")) {
                    m.verbs.push((st.item_type.clone(), id, clsid));
                }
            }
            "FileTypeAssociation" if open => {
                m.ftas.push(Default::default());
                st.fta = Some(m.ftas.len() - 1);
            }
            "FileType" if open => st.shell_new = attr(e, "ShellNewFileName").map(|f| (f, attr(e, "ShellNewDisplayName").unwrap_or_default())),
            "Class" => {
                if let (Some(id), Some(path)) = (attr(e, "Id"), attr(e, "Path")) {
                    m.classes.insert(id.to_lowercase(), path);
                }
            }
            _ => {}
        }
    };

    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => {
                handle(&e, &stack, &mut m, &mut st, true);
                stack.push(e.local_name().as_ref().to_string());
            }
            Ok(Event::Empty(e)) => handle(&e, &stack, &mut m, &mut st, false),
            Ok(Event::End(e)) => {
                match e.local_name().as_ref() {
                    "FileTypeAssociation" => st.fta = None,
                    "FileType" => st.shell_new = None,
                    _ => {}
                }
                stack.pop();
            }
            Ok(Event::Text(t)) => {
                let text = unescape(t.xml10_content().trim());
                let in_props = stack.iter().any(|s| s == "Properties") && !stack.iter().any(|s| s == "Applications");
                match stack.last().map(|v| v.as_str()) {
                    Some("DisplayName") if in_props && m.display_name.is_empty() => m.display_name = text,
                    Some("PublisherDisplayName") if in_props => m.publisher = text,
                    Some("Logo") if in_props => m.logo = text,
                    Some("FileType") => {
                        if let Some((file, display)) = st.shell_new.take() {
                            let ext = text.trim().to_lowercase();
                            if ext.starts_with('.') && ext.len() > 1 {
                                m.shell_new.push(PackagedNew { ext, file, display, fta: st.fta });
                            }
                        }
                    }
                    // 文件类型自己的名字和图标
                    Some(tag @ ("DisplayName" | "Logo")) => {
                        if let Some(f) = st.fta.and_then(|i| m.ftas.get_mut(i)) {
                            if tag == "Logo" {
                                f.1 = text;
                            } else {
                                f.0 = text;
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    m
}

/// ms-resource:AppName → 用 SHLoadIndirectString 取本地化文字
fn resolve_ms_resource(full_name: &str, pkg_name: &str, v: &str) -> String {
    let Some(rest) = v.strip_prefix("ms-resource:") else {
        return v.to_string();
    };
    let uri = if rest.starts_with("//") {
        format!("ms-resource:{rest}")
    } else if let Some(p) = rest.strip_prefix('/') {
        format!("ms-resource://{pkg_name}/{p}")
    } else if rest.contains('/') {
        format!("ms-resource://{pkg_name}/{rest}")
    } else {
        format!("ms-resource://{pkg_name}/resources/{rest}")
    };
    // 少数包的文字不在 resources 下面，直接按写的路径再找一次
    let direct = format!("ms-resource://{pkg_name}/{}", rest.trim_start_matches('/'));
    [uri, direct].iter().map(|u| resolve_indirect(&format!("@{{{full_name}?{u}}}"))).find(|s| !s.is_empty()).unwrap_or_else(|| pkg_name.to_string())
}

/// 应用包显示的名字：包自己的 → 里面应用的 → 都读不出来时用包名的最后一段（Clipchamp.Clipchamp → Clipchamp）
fn package_name(full_name: &str, m: &Manifest) -> String {
    let found = [&m.display_name, &m.app_name].into_iter().filter(|v| !v.is_empty()).map(|v| resolve_ms_resource(full_name, &m.name, v)).find(|s| !s.is_empty() && *s != m.name && !s.starts_with("ms-resource:"));
    let name = found.unwrap_or_else(|| {
        let last = m.name.rsplit('.').next().unwrap_or(&m.name);
        let words = humanize(last);
        if words.chars().any(char::is_alphabetic) {
            words
        } else {
            m.name.clone()
        }
    });
    // “TeraCopy Shell Extension”说的是包里装的组件，软件是 TeraCopy；“PDFToolExtension”这种连着写的拆开
    match name.strip_suffix("Extension").filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric())) {
        Some(tool) => humanize(tool),
        None => component_subject(&name).filter(|n| !n.is_empty()).map(str::to_string).unwrap_or(name),
    }
}

/// 找应用图标：Assets\Square44x44Logo.png 实际文件常带 .scale-200 / .targetsize-32 后缀
pub(crate) fn find_logo(root: &Path, logo: &str) -> Option<PathBuf> {
    if logo.is_empty() {
        return None;
    }
    let rel = Path::new(logo);
    let direct = root.join(rel);
    let dir = root.join(rel.parent()?);
    let stem = rel.file_stem()?.to_string_lossy().to_lowercase();
    let same_name = |p: &PathBuf| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with(&format!("{stem}.")));
    let mut cands: Vec<PathBuf> = std::fs::read_dir(&dir).map(|entries| entries.flatten().map(|e| e.path()).filter(same_name).collect()).unwrap_or_default();
    let score = |p: &PathBuf| {
        let n = p.to_string_lossy().to_lowercase();
        // 高对比度主题用的（contrast-black）只有黑白两色
        if n.contains("contrast-") {
            20
        } else if n.contains("targetsize-48_altform-unplated") {
            0
        } else if n.contains("targetsize-32_altform-unplated") {
            1
        } else if n.contains("altform-unplated") {
            2
        } else if n.contains("targetsize-48") || n.contains("targetsize-32") {
            3
        } else if n.contains("scale-200") {
            4
        } else if n.contains("scale-100") {
            5
        } else {
            9
        }
    };
    cands.sort_by_key(score);
    cands.into_iter().next().or_else(|| direct.is_file().then_some(direct))
}

/// 图片类扩展名：在这些文件上右键，属于“图片”场景
pub const IMAGE_EXTS: &[&str] = &[
    ".png", ".jpg", ".jpeg", ".jpe", ".jfif", ".gif", ".bmp", ".dib", ".webp", ".heic", ".heif", ".avif", ".tif", ".tiff", ".ico", ".svg", ".raw", ".dng", ".arw", ".cr2", ".nef",
];

fn scene_for(item_type: &str) -> Option<Scene> {
    let t = item_type.trim().to_lowercase();
    Some(match t.as_str() {
        "*" => Scene::File,
        "directory" | "folder" => Scene::Folder,
        r"directory\background" => Scene::Background,
        "drive" => Scene::Drive,
        t if IMAGE_EXTS.contains(&t) => Scene::Image,
        t if t.starts_with('.') => Scene::File,
        _ => return None,
    })
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
struct CommandInfo {
    title: Option<String>,
    /// GetIcon 给的图标位置，比如 "C:\…\app.exe,-101"
    icon: Option<String>,
}

/// 问过的标题，按 CLSID（小写）存。应用包更新了（包全名变了）就重新问
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Cached {
    package: String,
    checked: u64,
    #[serde(flatten)]
    info: CommandInfo,
}

/// 问法改过后加一：以前没问到标题的，用新办法再问一次
const REVISION: u32 = 1;

#[derive(Default, Serialize, Deserialize)]
struct TitleCache {
    #[serde(default)]
    revision: u32,
    #[serde(default)]
    entries: HashMap<String, Cached>,
}

/// 问到了的，30 天后再确认一次；没问到的（组件没响应），一天后再试
const KEEP_MS: u64 = 30 * 24 * 3600 * 1000;
const RETRY_MS: u64 = 24 * 3600 * 1000;
/// 所有组件一起问，总共最多等这么久
const QUERY_BUDGET: Duration = Duration::from_millis(2500);

static TITLES: Mutex<Option<TitleCache>> = Mutex::new(None);

impl TitleCache {
    fn load(bytes: &[u8]) -> TitleCache {
        let mut c: TitleCache = serde_json::from_slice(bytes).unwrap_or_default();
        if c.revision != REVISION {
            c.revision = REVISION;
            c.entries.retain(|_, e| e.info.title.is_some());
        }
        c
    }
}

impl Cached {
    fn fresh(&self, package: &str, now: u64) -> bool {
        let age = now.saturating_sub(self.checked);
        self.package == package && age < if self.info.title.is_some() { KEEP_MS } else { RETRY_MS }
    }
}

pub fn take_pwstr(p: windows::core::PWSTR) -> Option<String> {
    let s = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
    s
}

/// 向 COM 对象问它在菜单里显示的标题和图标。有的组件要知道右键的是什么才肯回答（百度网盘），这时拿示例对象再问一次。
/// 只用进程外激活（CLSCTX_LOCAL_SERVER），扩展出问题也不会拖垮我们。
unsafe fn query_one(clsid: &str, sample: Option<&Path>) -> CommandInfo {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let info = (|| {
        let guid = CLSIDFromString(&HSTRING::from(clsid)).ok()?;
        let cmd: IExplorerCommand = CoCreateInstance(&guid, None, CLSCTX_LOCAL_SERVER).ok()?;
        let filled = |s: &String| !s.trim().is_empty();
        let mut title = cmd.GetTitle(None::<&IShellItemArray>).ok().and_then(take_pwstr).filter(filled);
        let mut icon = cmd.GetIcon(None::<&IShellItemArray>).ok().and_then(take_pwstr).filter(filled);
        if title.is_none() || icon.is_none() {
            if let Some(items) = sample.and_then(item_array) {
                // 标题里带着示例文件名字的（“压缩为“报告.zip””）只对那个文件成立，不能当菜单项的名字
                title = title.or_else(|| cmd.GetTitle(&items).ok().and_then(take_pwstr).filter(|t| !names_sample(t)));
                icon = icon.or_else(|| cmd.GetIcon(&items).ok().and_then(take_pwstr));
            }
        }
        Some(CommandInfo { title, icon })
    })();
    CoUninitialize();
    let mut info = info.unwrap_or_default();
    info.title = info.title.map(|s| clean_label(&s)).filter(|s| !s.is_empty());
    info.icon = info.icon.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    info
}

/// 一起问，每个组件一个线程，总共最多等 QUERY_BUDGET。没按时回答的就当没问到
fn query_all(wanted: &[&Wanted]) -> HashMap<String, CommandInfo> {
    let (tx, rx) = mpsc::channel();
    for w in wanted {
        let (tx, c, sample) = (tx.clone(), w.clsid.clone(), w.sample.clone());
        std::thread::spawn(move || {
            let info = unsafe { query_one(&c.to_uppercase(), sample.as_deref()) };
            let _ = tx.send((c, info));
        });
    }
    drop(tx);
    let deadline = Instant::now() + QUERY_BUDGET;
    let mut out = HashMap::new();
    while out.len() < wanted.len() {
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok((c, info)) => {
                out.insert(c, info);
            }
            Err(_) => break,
        }
    }
    out
}

/// GetState 给的状态里表示“不显示”的那一位（ECS_HIDDEN）
const STATE_HIDDEN: u32 = 0x2;
/// GetFlags 里表示“有子菜单”的那一位（ECF_HASSUBCOMMANDS）
const FLAG_SUBMENU: u32 = 0x1;

/// 1×1 的透明 PNG，做示例图片用
const PNG_1PX: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x04, 0x00, 0x00, 0x00, 0xb5,
    0x1c, 0x0c, 0x02, 0x00, 0x00, 0x00, 0x0b, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x64, 0x60, 0x00, 0x00, 0x00, 0x06, 0x00, 0x02, 0x30, 0x81, 0xd0, 0x2f, 0x00, 0x00, 0x00,
    0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// 替用户右键的示例对象：一个 .docx、一张 .png、一个文件夹、桌面、系统盘。
/// 名字和预览上方示例对象的名字一样，菜单里“压缩为“报告.zip””这样的文字才对得上
pub(crate) struct Samples {
    pub(crate) file: PathBuf,
    pub(crate) image: PathBuf,
    pub(crate) folder: PathBuf,
    pub(crate) desktop: PathBuf,
    pub(crate) drive: PathBuf,
}

impl Samples {
    /// 放在临时文件夹里，没有就建
    pub(crate) fn new() -> Option<Samples> {
        let dir = std::env::temp_dir().join("Tidyclick").join("menu");
        let folder = dir.join(local("项目", "Projects"));
        std::fs::create_dir_all(&folder).ok()?;
        let file = dir.join(local("报告.docx", "Report.docx"));
        let image = dir.join(local("截图.png", "Photo.png"));
        if !file.is_file() {
            std::fs::write(&file, b"").ok()?;
        }
        if !image.is_file() {
            std::fs::write(&image, PNG_1PX).ok()?;
        }
        let drive = PathBuf::from(format!(r"{}\", std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())));
        // 预览的空白处是桌面
        let desktop = open(Hive::Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders").and_then(|k| get_str(&k, "Desktop")).map(PathBuf::from).filter(|p| p.is_dir()).unwrap_or_else(|| folder.clone());
        Some(Samples { file, image, folder, desktop, drive })
    }

    fn path(&self, scene: Scene) -> Option<&Path> {
        match scene {
            Scene::File => Some(&self.file),
            Scene::Image => Some(&self.image),
            Scene::Folder => Some(&self.folder),
            Scene::Background => Some(&self.desktop),
            Scene::Drive => Some(&self.drive),
            Scene::New | Scene::SendTo => None,
        }
    }

    /// 要问的位置和对应的示例。对所有文件出现的项，右键图片时也会出现，所以也拿图片问一次。
    /// 只对某些文件类型出现的项（types 不空），示例不是那种文件时资源管理器根本不会问它，这里也不问
    fn asks(&self, scenes: &[Scene], types: &BTreeSet<String>) -> Vec<(Scene, PathBuf)> {
        let mut all = scenes.to_vec();
        if all.contains(&Scene::File) && !all.contains(&Scene::Image) {
            all.push(Scene::Image);
        }
        let fits = |p: &Path| {
            let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default();
            types.is_empty() || types.contains(&ext)
        };
        all.into_iter()
            .filter_map(|s| self.path(s).map(|p| (s, p.to_path_buf())))
            .filter(|(s, p)| !matches!(s, Scene::File | Scene::Image) || fits(p.as_path()))
            .collect()
    }
}

pub fn item_array(path: &Path) -> Option<IShellItemArray> {
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(&HSTRING::from(path.to_string_lossy().as_ref()), None::<&IBindCtx>) }.ok()?;
    unsafe { SHCreateShellItemArrayFromShellItem(&item) }.ok()
}

/// 问一个打包扩展的结果：在哪些位置它说不显示、各个位置上的文字、有没有子菜单、问它时有没有出错
#[derive(Default)]
struct Answer {
    hidden: Vec<Scene>,
    titles: BTreeMap<Scene, String>,
    submenu: bool,
    failed: bool,
}

/// 右键示例对象时，组件自己说不显示的位置、它在每个位置上的文字，以及它有没有子菜单。
/// 只问 GetState、GetTitle 和 GetFlags，不会执行命令。
/// 组件建不起来时给 None；某个示例问不到（出错）就当它显示，和 Win11 一级菜单一样（经典菜单里不放，见 MenuItem::state_failed）
unsafe fn hidden_scenes(clsid: &str, asks: &[(Scene, PathBuf)], ctx: CLSCTX) -> Option<Answer> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let hidden = (|| {
        let guid = CLSIDFromString(&HSTRING::from(clsid)).ok()?;
        let cmd: IExplorerCommand = CoCreateInstance(&guid, None, ctx).ok()?;
        let submenu = cmd.GetFlags().is_ok_and(|f| f & FLAG_SUBMENU != 0);
        let mut answer = Answer { submenu, ..Default::default() };
        for (scene, path) in asks {
            let Some(items) = item_array(path) else { continue };
            match cmd.GetState(&items, false) {
                Ok(st) if st & STATE_HIDDEN != 0 => {
                    answer.hidden.push(*scene);
                    continue;
                }
                Ok(_) => {}
                Err(_) => answer.failed = true,
            }
            // 同一个组件在不同地方可以是不同的命令（Bandizip 在文件上是压缩、在空白处是新建文件夹）
            if let Some(title) = cmd.GetTitle(&items).ok().and_then(take_pwstr).map(|t| clean_label(&t)).filter(|t| !t.is_empty()) {
                answer.titles.insert(*scene, title);
            }
        }
        Some(answer)
    })();
    CoUninitialize();
    hidden
}

/// 每个菜单项现在在哪些位置被组件自己藏起来了、有没有子菜单。一起问，总共最多等 QUERY_BUDGET；没按时回答的当作显示
fn hidden_all(asks: Vec<(String, Vec<(Scene, PathBuf)>)>) -> HashMap<String, Answer> {
    let (tx, rx) = mpsc::channel();
    for (cl, paths) in asks {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let hidden = unsafe { hidden_scenes(&cl.to_uppercase(), &paths, CLSCTX_LOCAL_SERVER) };
            let _ = tx.send((cl, hidden.unwrap_or_default()));
        });
    }
    drop(tx);
    let deadline = Instant::now() + QUERY_BUDGET;
    let mut out = HashMap::new();
    while let Ok((cl, hidden)) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        out.insert(cl, hidden);
    }
    out
}

/// Windows 自己的“发送到我的手机”（手机连接）。它不在注册表的菜单项里，是 ntshrui.dll 里的一个命令，
/// 和应用的组件一样能问它右键哪些东西时显示。被“Shell Extensions\Blocked”屏蔽了就不显示
const SEND_TO_PHONE: &str = "{2F788D0F-1317-441B-86D2-4725301BD49D}";

pub fn send_to_phone(reg: &dyn Registry) -> Vec<Scene> {
    if [Hive::Hkcu, Hive::Hklm].into_iter().any(|h| reg.get(h, BLOCKED, SEND_TO_PHONE).ok().flatten().is_some()) {
        return vec![];
    }
    let Some(samples) = Samples::new() else {
        return vec![];
    };
    let asks = samples.asks(&[Scene::File, Scene::Folder], &BTreeSet::new());
    let all: Vec<Scene> = asks.iter().map(|(s, _)| *s).collect();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(unsafe { hidden_scenes(SEND_TO_PHONE, &asks, CLSCTX_INPROC_SERVER) });
    });
    match rx.recv_timeout(QUERY_BUDGET) {
        Ok(Some(answer)) => all.into_iter().filter(|s| !answer.hidden.contains(s)).collect(),
        _ => vec![],
    }
}

/// 要问标题的一个菜单组件
struct Wanted {
    clsid: String,
    package: String,
    /// 它会出现的位置上的一个示例对象
    sample: Option<PathBuf>,
}

/// 每个菜单项的标题和图标：先查缓存，过期或没有的一起去问，再存回去
fn command_infos(wanted: &[Wanted], cache_file: Option<&Path>) -> HashMap<String, CommandInfo> {
    let now = now_ms();
    let mut guard = TITLES.lock().unwrap_or_else(|e| e.into_inner());
    let cache = guard.get_or_insert_with(|| TitleCache::load(&cache_file.and_then(|p| std::fs::read(p).ok()).unwrap_or_default()));
    let stale: Vec<&Wanted> = wanted.iter().filter(|w| !cache.entries.get(&w.clsid).is_some_and(|c| c.fresh(&w.package, now))).collect();
    if !stale.is_empty() {
        let mut got = query_all(&stale);
        for w in stale {
            let info = got.remove(&w.clsid).unwrap_or_default();
            cache.entries.insert(w.clsid.clone(), Cached { package: w.package.clone(), checked: now, info });
        }
        if let Some(p) = cache_file {
            if let Ok(bytes) = serde_json::to_vec(&*cache) {
                let _ = std::fs::write(p, bytes);
            }
        }
    }
    wanted.iter().map(|w| (w.clsid.clone(), cache.entries.get(&w.clsid).map(|c| c.info.clone()).unwrap_or_default())).collect()
}

/// 把 GetIcon 给的图标位置转成图片。只画了菜单里用的 16px 的放第二个：放大会发虚，列表里改用软件的图标
fn command_icon(spec: Option<&str>) -> (Option<String>, Option<String>) {
    let Some((path, index)) = spec.map(parse_icon_spec) else { return (None, None) };
    let icon = if path.to_lowercase().ends_with(".png") { file_data_url(Path::new(&path)) } else { icon_data_url(&path, index) };
    if largest_icon(&path, index).is_some_and(|side| side < 24) {
        (None, icon)
    } else {
        (icon, None)
    }
}

/// 只说了在哪出现、没说做什么的命令代号，不放进名字里（百度网盘的是 File 和 Directory）
const GENERIC_VERBS: &[&str] = &["file", "files", "allfiles", "all files", "directory", "folder", "background", "directory background", "drive", "image", "menu", "context menu", "open"];

/// PowerRenameCommand → Power Rename
fn humanize(id: &str) -> String {
    let id = id.trim_end_matches("Command").trim_end_matches("Verb");
    let mut out = String::new();
    let chars: Vec<char> = id.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        // 连着的大写字母是一个词：PDFShell → PDF Shell
        let starts_word = i > 0 && c.is_uppercase() && (!chars[i - 1].is_uppercase() || chars.get(i + 1).is_some_and(|n| n.is_lowercase()));
        if starts_word && !out.ends_with(' ') {
            out.push(' ');
        }
        out.push(if c == '_' { ' ' } else { c });
    }
    out.trim().to_string()
}

struct Acc {
    name: String,
    verb_id: String,
    /// 应用包全名（带版本号），更新后要重新问标题
    package: String,
    scenes: BTreeSet<Scene>,
    /// 声明的扩展名；all_files 为真时对所有文件都出现
    types: BTreeSet<String>,
    all_files: bool,
    source: Source,
    detail: String,
}

/// 程序文件属于哪个软件；看不出来时还用应用包自己的名字
fn app_source(file: &Path, package: &Source) -> Source {
    let s = source_for_file(Some(&file.to_string_lossy()));
    if s.id == "unknown" || s.system || s.name.is_empty() {
        return package.clone();
    }
    Source { icon: s.icon.clone().or_else(|| package.icon.clone()), ..s }
}

/// 组件自己说的标题和图标
pub struct Command {
    pub title: String,
    pub icon: Option<String>,
}

#[derive(Default)]
pub struct Packaged {
    pub items: Vec<MenuItem>,
    /// 有没有应用给图片提供“AI 操作”
    pub ai_actions: bool,
    /// 问到了标题的组件，按 CLSID（小写，带花括号）
    pub commands: HashMap<String, Command>,
}

/// 扫出应用包加的菜单项。cache_file：存标题的文件（titles.json），None 时只在内存里记
pub fn scan_packaged(reg: &dyn Registry, win11: bool, cache_file: Option<&Path>) -> Packaged {
    let Some(repo) = open(Hive::Hkcu, REPO) else {
        return Packaged::default();
    };
    let mut ai_actions = false;
    let apps_root = windows_apps_root();
    let mut by_clsid: BTreeMap<String, Acc> = BTreeMap::new();
    // 应用包自带的“新建”项（新版画图的“BMP 图像”、记事本的“文本文档”）
    let mut news: Vec<MenuItem> = Vec::new();

    for full_name in repo.enum_keys().flatten() {
        let Some(k) = open(Hive::Hkcu, &format!(r"{REPO}\{full_name}")) else {
            continue;
        };
        let Some(root) = get_str(&k, "PackageRootFolder") else {
            continue;
        };
        let root = PathBuf::from(root);
        let Some((manifest, meta)) = manifest_candidates(&root, apps_root.as_deref(), &full_name).into_iter().find_map(|p| std::fs::metadata(&p).ok().filter(|m| m.is_file()).map(|m| (p, m))) else {
            continue;
        };
        if meta.len() > 4 * 1024 * 1024 {
            continue;
        }
        let Ok(xml) = std::fs::read_to_string(&manifest) else {
            continue;
        };
        // 右键图片时的“AI 操作”来自照片和画图声明的 AI 操作
        if (full_name.starts_with("Microsoft.Windows.Photos_") || full_name.starts_with("Microsoft.Paint_")) && xml.contains("com.microsoft.windows.ai.actions") {
            ai_actions = true;
        }
        if !xml.contains("FileExplorerContextMenus") && !xml.contains("ShellNewFileName") {
            continue;
        }
        let m = parse_manifest(&xml);
        if m.verbs.is_empty() && m.shell_new.is_empty() {
            continue;
        }
        let display = package_name(&full_name, &m);
        let publisher = resolve_ms_resource(&full_name, &m.name, &m.publisher);
        let system = is_system_path(&root.to_string_lossy());
        // 图标可能在外部位置，也可能打在包里
        let install = manifest.parent().map(Path::to_path_buf).unwrap_or_else(|| root.clone());
        let icon = [&m.tile, &m.logo].into_iter().find_map(|l| find_logo(&root, l).or_else(|| find_logo(&install, l))).and_then(|p| file_data_url(&p));
        let source = Source {
            id: slug(&display),
            name: display,
            publisher,
            icon,
            system,
        };
        // 清单不在 PackageRootFolder 里的，是给传统程序加 Win11 菜单的包（PowerToys、QQ、VS Code 等）。
        // 这种按程序文件归到那个软件名下，和它的经典菜单项放在一组，不另起一组叫“PowerToys PowerRename Context Menu”
        // 整个包就在软件自己的文件夹里注册的（TeraCopy）也是
        let external = install != root || !root.to_string_lossy().to_lowercase().contains(r"\windowsapps\");
        news.extend(m.shell_new.iter().map(|n| packaged_new(n, &m, &full_name, &install, &source)));
        for (item_type, verb_id, clsid) in &m.verbs {
            let cl = clsid.trim().to_lowercase();
            let cl = if cl.starts_with('{') { cl } else { format!("{{{cl}}}") };
            let class_file = m.classes.get(cl.trim_matches(|c| c == '{' || c == '}')).or_else(|| m.classes.get(&cl)).map(|p| root.join(p));
            let detail = class_file.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| root.to_string_lossy().into_owned());
            let acc = by_clsid.entry(cl).or_insert_with(|| Acc {
                name: String::new(),
                verb_id: verb_id.clone(),
                package: full_name.clone(),
                scenes: BTreeSet::new(),
                types: BTreeSet::new(),
                all_files: false,
                source: match class_file.filter(|f| external && f.is_file()) {
                    Some(f) => app_source(&f, &source),
                    None => source.clone(),
                },
                detail,
            });
            if let Some(s) = scene_for(item_type) {
                acc.scenes.insert(s);
            }
            let t = item_type.trim().to_lowercase();
            if t == "*" {
                acc.all_files = true;
            } else if t.starts_with('.') {
                acc.types.insert(t);
            }
        }
    }

    by_clsid.retain(|_, a| !a.scenes.is_empty());
    let samples = Samples::new();
    let no_types = BTreeSet::new();
    let asks: Vec<(String, Vec<(Scene, PathBuf)>)> = by_clsid
        .iter()
        .map(|(cl, a)| (cl.clone(), samples.as_ref().map(|s| s.asks(&a.scenes.iter().copied().collect::<Vec<_>>(), if a.all_files { &no_types } else { &a.types })).unwrap_or_default()))
        .collect();
    let wanted: Vec<Wanted> = by_clsid.values().zip(&asks).map(|(a, (cl, ask))| Wanted { clsid: cl.clone(), package: a.package.clone(), sample: ask.first().map(|(_, p)| p.clone()) }).collect();
    let mut infos = command_infos(&wanted, cache_file);
    let commands = infos.iter().filter_map(|(cl, i)| Some((cl.clone(), Command { title: i.title.clone()?, icon: command_icon(i.icon.as_deref()).0 }))).collect();
    let mut hidden = if samples.is_some() { hidden_all(asks) } else { HashMap::new() };

    let items = by_clsid
        .into_iter()
        .map(|(cl, mut a)| {
            let clsid = cl.to_uppercase();
            let info = infos.remove(&cl).unwrap_or_default();
            let (icon, small) = command_icon(info.icon.as_deref());
            a.name = info.title.unwrap_or_else(|| {
                let h = humanize(&a.verb_id);
                if h.is_empty() || GENERIC_VERBS.contains(&h.to_lowercase().as_str()) {
                    a.source.name.clone()
                } else {
                    format!("{} · {}", a.source.name, h)
                }
            });
            let file_types: Vec<String> = if a.all_files { vec![] } else { a.types.into_iter().collect() };
            let Answer { hidden: hidden_in, mut titles, submenu, failed: state_failed } = hidden.remove(&cl).unwrap_or_default();
            titles.retain(|_, t| *t != a.name);
            let target = Target::Clsid(clsid.clone());
            let enabled = !is_disabled(reg, ItemKind::Packaged, &target);
            let needs_admin = reg.get(Hive::Hklm, BLOCKED, &clsid).ok().flatten().is_some();
            let foreign = !enabled && blocked_by_other(reg, &clsid);
            MenuItem {
                id: format!("pkg:{cl}"),
                name: a.name,
                kind: ItemKind::Packaged,
                layer: if win11 { Layer::Modern } else { Layer::Classic },
                scenes: a.scenes.into_iter().collect(),
                enabled,
                source: a.source,
                icon,
                submenu,
                extended: false,
                needs_restart: true,
                needs_admin,
                file: Some(a.detail.clone()),
                detail: a.detail,
                locations: vec![format!(r"HKEY_CLASSES_ROOT\PackagedCom\ClassIndex\{clsid}")],
                file_types,
                raw_name: None,
                foreign,
                custom: false,
                locked: false,
                missing: false,
                hidden_in,
                titles,
                menu_rows: Default::default(),
                menu_icon: small,
                cost_ms: None,
                state_failed,
                target,
            }
        })
        .chain(news)
        .collect();
    Packaged { items, ai_actions, commands }
}

/// 应用包自带的一个“新建”项。它不在注册表里，Windows 也没有提供关闭方法（只能卸载那个应用），
/// 所以只列出来、锁住，好让列表和预览跟真实菜单一致
fn packaged_new(n: &PackagedNew, m: &Manifest, full_name: &str, install: &Path, source: &Source) -> MenuItem {
    let (type_name, type_logo) = n.fta.and_then(|i| m.ftas.get(i)).cloned().unwrap_or_default();
    // 取不到本地化文字时 resolve_ms_resource 会给包名，那不算名字
    let resolve = |v: &str| {
        if v.is_empty() {
            String::new()
        } else {
            clean_label(&resolve_ms_resource(full_name, &m.name, v))
        }
    };
    let name = [n.display.as_str(), type_name.as_str()]
        .into_iter()
        .map(resolve)
        .find(|s| !s.is_empty() && *s != m.name && !s.starts_with("ms-resource:"))
        .unwrap_or_else(|| format!("{} {}", n.ext.trim_start_matches('.').to_uppercase(), local("文件", "file")));
    let icon = find_logo(install, &type_logo).and_then(|p| file_data_url(&p)).or_else(|| source.icon.clone());
    MenuItem {
        id: format!("new:{}", n.ext),
        name,
        kind: ItemKind::ShellNew,
        layer: Layer::Classic,
        scenes: vec![Scene::New],
        enabled: true,
        source: source.clone(),
        icon,
        submenu: false,
        extended: false,
        needs_restart: false,
        needs_admin: false,
        detail: format!("{} · {}", n.ext, install.join(&n.file).to_string_lossy()),
        locations: vec![],
        file_types: vec![],
        raw_name: None,
        foreign: false,
        file: None,
        custom: false,
        locked: true,
        missing: false,
        hidden_in: vec![],
        titles: Default::default(),
        menu_rows: Default::default(),
        menu_icon: None,
        cost_ms: None,
        state_failed: false,
        target: Target::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPS: &str = r"C:\Program Files\WindowsApps";

    #[test]
    fn new_menu_entries_are_read_from_file_types() {
        let xml = r#"<Package><Identity Name="Microsoft.WindowsNotepad"/><Applications><Application><Extensions>
            <uap:Extension Category="windows.fileTypeAssociation"><uap:FileTypeAssociation Name="txt">
              <uap:DisplayName>ms-resource:Resources/TxtName</uap:DisplayName>
              <uap:Logo>Assets\TxtIcon.png</uap:Logo>
              <uap:SupportedFileTypes>
                <uap:FileType uap4:ShellNewFileName="Assets\NewTextDocument.txt" uap4:ShellNewDisplayName="ms-resource:Resources/ShellNewDisplayName_Txt">.TXT</uap:FileType>
                <uap:FileType>.log</uap:FileType>
              </uap:SupportedFileTypes>
            </uap:FileTypeAssociation></uap:Extension>
            <uap:Extension Category="windows.fileTypeAssociation"><uap:FileTypeAssociation Name="ini"><uap:SupportedFileTypes><uap:FileType>.ini</uap:FileType></uap:SupportedFileTypes></uap:FileTypeAssociation></uap:Extension>
          </Extensions></Application></Applications></Package>"#;
        let m = parse_manifest(xml);
        assert_eq!(
            m.shell_new,
            vec![PackagedNew { ext: ".txt".into(), file: r"Assets\NewTextDocument.txt".into(), display: "ms-resource:Resources/ShellNewDisplayName_Txt".into(), fta: Some(0) }]
        );
        assert_eq!(m.ftas[0], ("ms-resource:Resources/TxtName".to_string(), r"Assets\TxtIcon.png".to_string()));
        assert_eq!(m.ftas.len(), 2);
        assert!(m.verbs.is_empty());
    }

    #[test]
    fn manifest_is_looked_up_in_windows_apps_for_packages_with_an_external_location() {
        let found = manifest_candidates(Path::new(r"D:\Program Files\Bandizip\data"), Some(Path::new(APPS)), "BandizipShellext2_1.0.0.3_x64__y8jx0atjth7em");
        assert_eq!(
            found,
            vec![
                PathBuf::from(r"D:\Program Files\Bandizip\data\AppxManifest.xml"),
                PathBuf::from(r"C:\Program Files\WindowsApps\BandizipShellext2_1.0.0.3_x64__y8jx0atjth7em\AppxManifest.xml"),
            ]
        );
    }

    #[test]
    fn code_names_are_split_into_words() {
        assert_eq!(humanize("PowerRenameCommand"), "Power Rename");
        assert_eq!(humanize("PDFShellTool"), "PDF Shell Tool");
        assert_eq!(humanize("open_with"), "open with");
        assert_eq!(humanize("QQ"), "QQ");
    }

    #[test]
    fn a_package_without_readable_text_is_named_after_itself() {
        let named = |name: &str, display: &str, app: &str| package_name("x", &Manifest { name: name.into(), display_name: display.into(), app_name: app.into(), ..Default::default() });
        assert_eq!(named("Clipchamp.Clipchamp", "", ""), "Clipchamp");
        assert_eq!(named("Microsoft.WindowsNotepad", "", ""), "Windows Notepad");
        assert_eq!(named("QQExtension", "QQExtension", "QQ"), "QQ");
        assert_eq!(named("Vendor.App", "Some App", "Other"), "Some App");
        assert_eq!(named("PDFShellExt", "PDFToolExtension", ""), "PDF Tool");
        assert_eq!(named("Vendor.12345", "", ""), "Vendor.12345");
    }

    #[test]
    fn titles_not_found_before_are_asked_again_after_an_update() {
        let old = br#"{"entries":{"{a}":{"package":"P1","checked":5,"title":"Bandizip","icon":"x.ico"},"{b}":{"package":"P2","checked":5,"title":null,"icon":"y.ico"}}}"#;
        let c = TitleCache::load(old);
        assert_eq!(c.entries.keys().collect::<Vec<_>>(), ["{a}"]);
        // 存过一次以后就照常保留
        let mut c = c;
        c.entries.insert("{b}".into(), Cached { package: "P2".into(), checked: 9, info: CommandInfo::default() });
        assert_eq!(TitleCache::load(&serde_json::to_vec(&c).unwrap()).entries.len(), 2);
        assert!(TitleCache::load(b"").entries.is_empty());
    }

    #[test]
    fn odd_package_names_never_point_outside_windows_apps() {
        for name in [r"..\..\Windows", "a/b", "C:x", "..", ""] {
            assert_eq!(manifest_candidates(Path::new(r"C:\x"), Some(Path::new(APPS)), name).len(), 1, "{name}");
        }
    }

    #[test]
    fn reads_menus_declared_by_a_sparse_package() {
        let xml = r#"<Package xmlns:desktop4="d4" xmlns:desktop5="d5" xmlns:com="c">
  <Identity Name="QQExtension" />
  <Properties><DisplayName>QQExtension</DisplayName><PublisherDisplayName>Tencent</PublisherDisplayName><Logo>Assets\qq.png</Logo></Properties>
  <Applications><Application><uap:VisualElements DisplayName="QQ" Square44x44Logo="Assets\Square44x44Logo.png" /><Extensions>
    <desktop4:Extension Category="windows.fileExplorerContextMenus"><desktop4:FileExplorerContextMenus>
      <desktop5:ItemType Type="*"><desktop5:Verb Id="QQExtension" Clsid="CC19E147-7757-483C-B27F-3D81BCEB38F1" /></desktop5:ItemType>
    </desktop4:FileExplorerContextMenus></desktop4:Extension>
    <com:Extension Category="windows.comServer"><com:ComServer><com:SurrogateServer>
      <com:Class Id="CC19E147-7757-483C-B27F-3D81BCEB38F1" Path="qq_explorer_command.dll" ThreadingModel="STA"/>
    </com:SurrogateServer></com:ComServer></com:Extension>
  </Extensions></Application></Applications>
</Package>"#;
        let m = parse_manifest(xml);
        assert_eq!(m.name, "QQExtension");
        assert_eq!(m.tile, r"Assets\Square44x44Logo.png");
        assert_eq!(m.publisher, "Tencent");
        assert_eq!(m.verbs, vec![("*".to_string(), "QQExtension".to_string(), "CC19E147-7757-483C-B27F-3D81BCEB38F1".to_string())]);
        assert_eq!(m.classes.get("cc19e147-7757-483c-b27f-3d81bceb38f1").map(String::as_str), Some("qq_explorer_command.dll"));
    }
}
