//! 扫描经典菜单：静态命令（shell）和 Shell 扩展（shellex\ContextMenuHandlers）。
//! HKCU 和 HKLM 分开读，这样写的时候知道该写哪一边。
//! 除了所有文件、文件夹这些位置，也扫常见文件类型自己的菜单（.txt、.exe、.lnk 等）。

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use winreg::RegKey;

use crate::engine::{blocked_by_other, is_disabled, is_user_override, BLOCKED, LEGACY_DISABLE};
// 菜单项的内置名字跟着系统语言，和右键菜单里看到的一致
use crate::lang::{chinese, local};
use crate::model::{Foreign, ItemKind, KeyRef, Layer, MenuItem, Scene, Source, Target};
use crate::names::{component_subject, readable_for};
use crate::ops::{Hive, Registry};
use crate::win::fileinfo::{clean_label, clean_name, clsid_name, clsid_server, file_from_command, file_gone, icon_data_url, parse_icon_spec, resolve_indirect, source_for_file, version_info};
use crate::win::packaged::{Command, IMAGE_EXTS};
use crate::win::reg::{get_str, has_value, open};

/// 每个右键位置对应的注册表类型键（相对于 Software\Classes）。
/// 各种图片扩展名的 SystemFileAssociations\.xxx 在 roots() 里补上。
pub const ROOTS: &[(&str, &[Scene])] = &[
    ("*", &[Scene::File]),
    ("AllFilesystemObjects", &[Scene::File, Scene::Folder]),
    ("Directory", &[Scene::Folder]),
    ("Folder", &[Scene::Folder]),
    (r"Directory\Background", &[Scene::Background]),
    ("DesktopBackground", &[Scene::Background]),
    ("Drive", &[Scene::Drive]),
    (r"SystemFileAssociations\image", &[Scene::Image]),
];

/// 常见的文件类型。右键它们时，除了所有文件都有的项，还会出现挂在这个类型上的菜单项
pub const FILE_EXTS: &[&str] = &[
    ".txt", ".log", ".md", ".ini", ".csv", ".json", ".xml", ".html", ".htm", ".pdf", ".doc", ".docx", ".xls", ".xlsx", ".ppt", ".pptx", ".zip", ".7z", ".rar", ".tar", ".gz", ".iso", ".vhd",
    ".vhdx", ".exe", ".msi", ".dll", ".lnk", ".url", ".bat", ".cmd", ".ps1", ".vbs", ".reg", ".py", ".js", ".mp3", ".flac", ".wav", ".m4a", ".mp4", ".mkv", ".avi", ".mov", ".wmv", ".ttf",
    ".otf", ".cer", ".crt",
];

/// 一个右键位置对应的类型键
struct Root {
    path: String,
    scenes: &'static [Scene],
    /// 只对这些扩展名生效；None 表示这个位置的所有对象
    exts: Option<BTreeSet<String>>,
    /// 按文件类型的位置（ProgID、SystemFileAssociations\.xxx）。双击时执行的默认命令不列出来，关掉会打不开文件
    typed: bool,
}

const FILE: &[Scene] = &[Scene::File];
const IMAGE: &[Scene] = &[Scene::Image];

/// Software\Classes 下某个键的值，当前用户的优先
fn class_value(path: &str, name: &str) -> Option<String> {
    [Hive::Hkcu, Hive::Hklm].iter().find_map(|h| open(*h, &format!(r"Software\Classes\{path}")).and_then(|k| get_str(&k, name)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
}

/// 这种文件现在用哪个程序打开（ProgID）：用户自己选过的优先，其次是注册表里的默认值
fn progids(ext: &str) -> Vec<String> {
    let fe = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\{ext}");
    let mut out: Vec<String> = ["UserChoiceLatest", "UserChoice"].iter().filter_map(|sub| open(Hive::Hkcu, &format!(r"{fe}\{sub}")).and_then(|k| get_str(&k, "ProgId"))).collect();
    out.extend(class_value(ext, ""));
    out.retain(|p| !p.trim().is_empty() && p.len() < 200);
    out
}

fn roots() -> Vec<Root> {
    let mut out: Vec<Root> = ROOTS.iter().map(|(r, s)| Root { path: r.to_string(), scenes: s, exts: None, typed: false }).collect();
    // 同一个 ProgID 可能对应好几种扩展名（.txt、.log 都是 txtfile），合并成一个位置
    let mut typed: BTreeMap<String, Root> = BTreeMap::new();
    let mut add = |path: String, scenes: &'static [Scene], ext: &str| {
        let r = typed.entry(path.to_lowercase()).or_insert_with(|| Root { path, scenes, exts: Some(BTreeSet::new()), typed: true });
        if let Some(e) = r.exts.as_mut() {
            e.insert(ext.to_string());
        }
    };
    for (ext, scenes) in IMAGE_EXTS.iter().map(|e| (*e, IMAGE)).chain(FILE_EXTS.iter().map(|e| (*e, FILE))) {
        add(format!(r"SystemFileAssociations\{ext}"), scenes, ext);
        for p in progids(ext) {
            add(p, scenes, ext);
        }
        // 感知类型：SystemFileAssociations\text、video 等对同一类文件都生效（图片的已经在 ROOTS 里）
        if let Some(t) = class_value(ext, "PerceivedType").map(|t| t.to_lowercase()) {
            if t != "image" && t.chars().all(|c| c.is_ascii_alphanumeric()) {
                add(format!(r"SystemFileAssociations\{t}"), scenes, ext);
            }
        }
    }
    out.extend(typed.into_values());
    out
}

/// 双击时执行的命令：shell 键的默认值（可以是逗号分隔的列表，取第一个）；没有的话是 open，再没有就是第一个命令
fn default_verb(shell: &RegKey) -> Option<String> {
    if let Some(d) = get_str(shell, "").and_then(|d| d.split(',').next().map(|s| s.trim().to_lowercase())).filter(|s| !s.is_empty()) {
        return Some(d);
    }
    let verbs: Vec<String> = shell.enum_keys().flatten().collect();
    if verbs.iter().any(|v| v.eq_ignore_ascii_case("open")) {
        return Some("open".into());
    }
    verbs.first().map(|v| v.to_lowercase())
}

/// 记录一项出现在哪些扩展名上；出现在不限扩展名的位置，就是所有文件
#[derive(Default)]
struct Types {
    all: bool,
    exts: BTreeSet<String>,
}

impl Types {
    fn add(&mut self, exts: Option<&BTreeSet<String>>) {
        match exts {
            Some(e) => self.exts.extend(e.iter().cloned()),
            None => self.all = true,
        }
    }
    fn list(self) -> Vec<String> {
        if self.all {
            vec![]
        } else {
            self.exts.into_iter().collect()
        }
    }
}

/// 关掉会让基本操作失灵的系统命令，不列出来
const PROTECTED_VERBS: &[&str] = &[
    "open", "explore", "opennewwindow", "opennewprocess", "opennewtab", "find", "openas", "properties", "edit", "print", "printto", "runas", "runasuser",
];

/// 同理，这些系统 Shell 扩展不列出来：打开方式、发送到、新建、库
const PROTECTED_CLSIDS: &[&str] = &[
    "{09799afb-ad67-11d1-abcd-00c04fc30936}", // 打开方式
    "{7ba4c740-9e81-11cf-99d3-00aa004ae837}", // 发送到
    "{d969a300-e7ff-11d0-a93b-00a0c90f2719}", // 新建
    "{3dad6c5d-2167-4cae-9914-f99e41c12cfa}", // 库位置
    "{e82a2d71-5b2f-43a0-97b8-81be15854de8}", // 打开方式（应用商店）
    // 文件类型自己的处理程序，屏蔽了整个类型都会失灵
    "{00021401-0000-0000-c000-000000000046}", // 快捷方式
    "{fbf23b40-e3f0-101b-8488-00aa003e56f8}", // Internet 快捷方式
];

/// 常见系统扩展在菜单里的名字：中文、英文（它们的注册表名字是英文代号）
const KNOWN_NAMES: &[(&str, &str, &str)] = &[
    ("{09a47860-11b0-4da5-afa5-26d86198a780}", "使用 Microsoft Defender 扫描", "Scan with Microsoft Defender"),
    ("{f81e9010-6ea4-11ce-a7ff-00aa003ca9f6}", "授予访问权限", "Give access to"),
    ("{e2bf9676-5f8f-435c-97eb-11607a5bedf7}", "共享", "Share"),
    ("{470c0ebd-5d73-4d58-9ced-e91e22e23282}", "固定到“开始”屏幕", "Pin to Start"),
    ("{90aa3a4e-1cba-4233-b8bb-535773d48449}", "固定到任务栏", "Pin to taskbar"),
    ("{7ad84985-87b4-4a16-be58-8b72a5b390f7}", "投射到设备", "Cast to Device"),
    ("{596ab062-b4d2-4215-9f74-e9109b0a8153}", "还原以前的版本", "Restore previous versions"),
    ("{f3d06e7c-1e45-4a26-847e-f9fcdee59be0}", "复制文件地址", "Copy as path"),
    ("{e61bf828-5e63-4287-bef1-60b1a4fde0e3}", "工作文件夹", "Work Folders"),
    ("{a470f8cf-a1e8-4f65-8335-227475aa5c46}", "加密", "Encrypt"),
    ("{ffe2a43c-56b9-4bf5-9a79-cc6d4285608a}", "向左 / 向右旋转", "Rotate left / right"),
    ("{b41db860-64e4-11d2-9906-e49fadc173ca}", "WinRAR", "WinRAR"),
    ("{474c98ee-cf3d-41f5-80e3-4aab0ab04301}", "始终脱机可用", "Always available offline"),
    ("{a2a9545d-a0c2-42b4-9708-a0b2badd77c8}", "固定到“开始”菜单", "Pin to Start"),
    ("{b8cdcb65-b1bf-4b42-9428-1dfdb7ee92af}", "全部解压缩", "Extract All"),
];

/// 系统扩展常见的注册表键名（小写）和它们在菜单里显示的样子（中文、英文）
const KNOWN_KEYS: &[(&str, &str, &str)] = &[
    ("offline files", "始终脱机可用", "Always available offline"),
    ("start menu pin", "固定到“开始”菜单", "Pin to Start"),
    ("pintostartscreen", "固定到“开始”屏幕", "Pin to Start"),
    ("taskband pin", "固定到任务栏", "Pin to taskbar"),
    ("epp", "使用 Microsoft Defender 扫描", "Scan with Microsoft Defender"),
    ("modernsharing", "共享", "Share"),
    ("sharing", "授予访问权限", "Give access to"),
    ("playto", "投射到设备", "Cast to Device"),
    ("copyaspathmenu", "复制文件地址", "Copy as path"),
    ("workfolders", "工作文件夹", "Work Folders"),
    ("encryptionmenu", "加密 / 文件所有权", "Encrypt / File ownership"),
    ("compatibility", "兼容性疑难解答", "Troubleshoot compatibility"),
    ("filesyncex", "OneDrive", "OneDrive"),
    ("cscmenu", "始终脱机可用", "Always available offline"),
    ("open with", "打开方式", "Open with"),
    ("windowsdefender", "使用 Microsoft Defender 扫描", "Scan with Microsoft Defender"),
    ("opencontainingfoldermenu", "打开文件所在的位置", "Open file location"),
    ("installfont", "安装字体", "Install font"),
    ("nvappshext", "用图形处理器运行", "Run with graphics processor"),
    ("desktopslideshow", "下一个桌面背景", "Next desktop background"),
];

/// 只有 ExplorerCommandHandler、没有 MUIVerb 的系统命令，菜单上的文字要运行时才知道：按键名（小写）给出
const KNOWN_VERBS: &[(&str, &str, &str)] = &[
    (".spotlightlearnmore", "了解此图片", "Learn about this picture"),
    (".spotlightnextimage", "切换到下一张图片", "Switch to next picture"),
    ("editstickers", "添加或编辑贴纸", "Add or edit stickers"),
];

/// 系统扩展自带的英文说明（小写）和它们在菜单里显示的样子（中文、英文）
const KNOWN_TEXT: &[(&str, &str, &str)] = &[
    ("compressed archive folder context menu", "全部解压缩", "Extract All"),
    ("compressed (zipped) folder menu", "全部解压缩", "Extract All"),
    ("open containing folder menu", "打开文件所在的位置", "Open file location"),
];

/// 看起来像程序内部代号、而不是给人看的名字：YunShellExt、TortoiseSVN_ctx、gvimext
fn looks_like_code(name: &str, server: &str) -> bool {
    let n = name.trim();
    if n.is_empty() || n.contains(' ') || !n.is_ascii() {
        return false;
    }
    let lower = n.to_lowercase();
    let stem = Path::new(server).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    const SUFFIXES: &[&str] = &["ext", "ctx", "shlext", "shellex", "contextmenu", "ctxmenu", "cmenu", "menu", "handler", "hook", "shell"];
    n.contains('_') || lower == stem || SUFFIXES.iter().any(|s| lower.len() > s.len() && lower.ends_with(s))
}

pub fn is_guid(s: &str) -> bool {
    let s = s.trim();
    s.len() == 38 && s.starts_with('{') && s.ends_with('}') && s[1..37].chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// 由组件处理的静态命令（ExplorerCommandHandler）在菜单里显示的是组件给的标题和图标，不是注册表里那句文字。
/// 同一个组件也做了 Win11 菜单时已经问过它，直接用；没问到、注册表里又只有代号（baidunetdisk）时，用软件的名字
pub fn name_handler_verbs(items: &mut [MenuItem], commands: &HashMap<String, Command>) {
    for i in items.iter_mut().filter(|i| i.kind == ItemKind::StaticVerb && is_guid(&i.detail)) {
        let name = match commands.get(&i.detail.trim().to_lowercase()) {
            Some(c) => {
                i.icon = i.icon.take().or_else(|| c.icon.clone());
                c.title.clone()
            }
            None if is_code_word(&i.name) && !i.source.system && i.source.id != "unknown" => i.source.name.clone(),
            None => continue,
        };
        if name != i.name {
            i.raw_name = Some(std::mem::replace(&mut i.name, name));
        }
    }
}

/// 全小写的一个英文词，不像给人看的：baidunetdisk
fn is_code_word(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | '.'))
}

struct VerbAcc {
    name: String,
    scenes: BTreeSet<Scene>,
    types: Types,
    keys: Vec<KeyRef>,
    file: Option<String>,
    icon_spec: Option<String>,
    extended: bool,
    submenu: bool,
    detail: String,
}

struct HandlerAcc {
    names: Vec<String>,
    scenes: BTreeSet<Scene>,
    types: Types,
    locations: Vec<String>,
    /// 被别的工具停用的那几处
    foreign: Vec<Foreign>,
    /// 至少有一处没被别的工具停用
    active: bool,
}

pub fn scan_classic(reg: &dyn Registry) -> Vec<MenuItem> {
    let mut verbs: BTreeMap<String, VerbAcc> = BTreeMap::new();
    let mut handlers: BTreeMap<String, HandlerAcc> = BTreeMap::new();

    for root in roots() {
        let (scenes, exts) = (root.scenes, root.exts.as_ref());
        for hive in [Hive::Hkcu, Hive::Hklm] {
            let base = format!(r"Software\Classes\{}", root.path);
            // ---- 静态命令 ----
            let shell_path = format!(r"{base}\shell");
            if let Some(shell) = open(hive, &shell_path) {
                let default = if root.typed { default_verb(&shell) } else { None };
                for verb in shell.enum_keys().flatten() {
                    let vl = verb.to_lowercase();
                    if PROTECTED_VERBS.contains(&vl.as_str()) || default.as_deref() == Some(vl.as_str()) {
                        continue;
                    }
                    let path = format!(r"{shell_path}\{verb}");
                    // 我们为了隐藏系统级同名命令而建的键，不是一条单独的命令
                    if hive == Hive::Hkcu && is_user_override(reg, &path).unwrap_or(false) {
                        continue;
                    }
                    let Some(k) = open(hive, &path) else { continue };
                    if has_value(&k, "ProgrammaticAccessOnly") {
                        continue;
                    }
                    let raw = get_str(&k, "MUIVerb").filter(|s| !s.is_empty()).or_else(|| get_str(&k, "").filter(|s| !s.is_empty())).unwrap_or_else(|| verb.clone());
                    let mut name = clean_label(&resolve_indirect(&raw));
                    if name == verb {
                        if let Some(&(_, zh, en)) = KNOWN_VERBS.iter().find(|(v, ..)| *v == vl) {
                            name = local(zh, en).to_string();
                        }
                    }
                    if name.is_empty() {
                        continue;
                    }
                    let command = open(hive, &format!(r"{path}\command")).and_then(|c| get_str(&c, "").or_else(|| get_str(&c, "DelegateExecute").map(|d| format!("clsid:{d}"))));
                    let handler = get_str(&k, "ExplorerCommandHandler");
                    let (file, detail) = match (&command, &handler) {
                        (Some(c), _) if c.starts_with("clsid:") => (clsid_server(&c[6..]), c[6..].to_string()),
                        (Some(c), _) => (file_from_command(c), c.clone()),
                        (None, Some(h)) => (clsid_server(h), h.clone()),
                        _ => (None, String::new()),
                    };
                    let id = format!("verb:{}:{}", vl, file.as_deref().unwrap_or("").to_lowercase());
                    let acc = verbs.entry(id).or_insert_with(|| VerbAcc {
                        name: name.clone(),
                        scenes: BTreeSet::new(),
                        types: Types::default(),
                        keys: vec![],
                        file: file.clone(),
                        icon_spec: None,
                        extended: true,
                        submenu: false,
                        detail,
                    });
                    acc.scenes.extend(scenes.iter().copied());
                    acc.types.add(exts);
                    acc.keys.push(KeyRef { hive, path: path.clone() });
                    // 任何一个位置不需要按 Shift，就当作常规显示
                    acc.extended &= has_value(&k, "Extended");
                    acc.submenu |= has_value(&k, "SubCommands") || has_value(&k, "ExtendedSubCommandsKey") || open(hive, &format!(r"{path}\shell")).is_some();
                    if acc.icon_spec.is_none() {
                        acc.icon_spec = get_str(&k, "Icon").filter(|s| !s.trim().is_empty());
                    }
                }
            }

            // ---- Shell 扩展 ----
            // 文件类型自己的处理程序（ProgID\CLSID）不列出来
            let own = if root.typed { open(hive, &format!(r"{base}\CLSID")).and_then(|k| get_str(&k, "")).map(|s| s.trim().to_lowercase()) } else { None };
            // -ContextMenuHandlers 是 ContextMenuManager 停用时挪过去的地方
            for (folder, parked) in [("ContextMenuHandlers", false), ("-ContextMenuHandlers", true)] {
                let ext_path = format!(r"{base}\shellex\{folder}");
                let Some(ext) = open(hive, &ext_path) else {
                    continue;
                };
                for name in ext.enum_keys().flatten() {
                    let key_path = format!(r"{ext_path}\{name}");
                    let Some(k) = open(hive, &key_path) else {
                        continue;
                    };
                    let def = get_str(&k, "").unwrap_or_default();
                    let (def, key) = (def.trim(), name.trim());
                    let here = || KeyRef { hive, path: key_path.clone() };
                    // 资源管理器先看默认值，不是 CLSID 再看键名。前面加了 “-” 的是被别的工具停用的
                    let (clsid, foreign) = if is_guid(def) {
                        (def.to_string(), None)
                    } else if is_guid(key) {
                        (key.to_string(), None)
                    } else if let Some(c) = def.strip_prefix('-').map(str::trim).filter(|c| is_guid(c)) {
                        (c.to_string(), Some(Foreign::Dashed(here())))
                    } else if let Some(c) = key.strip_prefix('-').filter(|c| is_guid(c)) {
                        (c.to_string(), Some(Foreign::Moved { from: here(), to: format!(r"{ext_path}\{c}") }))
                    } else {
                        continue;
                    };
                    let foreign = if parked { Some(Foreign::Moved { from: here(), to: format!(r"{base}\shellex\ContextMenuHandlers\{name}") }) } else { foreign };
                    let cl = clsid.to_lowercase();
                    if PROTECTED_CLSIDS.contains(&cl.as_str()) || own.as_deref() == Some(cl.as_str()) {
                        continue;
                    }
                    let acc = handlers.entry(cl).or_insert_with(|| HandlerAcc {
                        names: vec![],
                        scenes: BTreeSet::new(),
                        types: Types::default(),
                        locations: vec![],
                        foreign: vec![],
                        active: false,
                    });
                    acc.scenes.extend(scenes.iter().copied());
                    acc.types.add(exts);
                    let shown = key.trim_start_matches('-');
                    if !is_guid(shown) {
                        acc.names.push(shown.to_string());
                    }
                    acc.locations.push(format!(r"{}\{key_path}", hive.full_name()));
                    match foreign {
                        Some(f) => acc.foreign.push(f),
                        None => acc.active = true,
                    }
                }
            }
        }
    }

    let mut items = Vec::new();

    for (id, v) in verbs {
        let source = match &v.file {
            Some(f) => source_for_file(Some(f)),
            None => Source::windows(),
        };
        let icon = v.icon_spec.as_deref().map(parse_icon_spec).and_then(|(p, i)| icon_data_url(&p, i));
        let target = Target::Verbs(v.keys.clone());
        let enabled = !is_disabled(reg, ItemKind::StaticVerb, &target);
        let custom = id.starts_with(&format!("verb:{}", crate::custom::PREFIX));
        items.push(MenuItem {
            id,
            name: v.name,
            kind: ItemKind::StaticVerb,
            layer: Layer::Classic,
            scenes: v.scenes.into_iter().collect(),
            enabled,
            icon,
            submenu: v.submenu,
            extended: v.extended,
            needs_restart: false,
            // 关闭写在当前用户下，不用管理员权限；只有系统级那份上已经有 LegacyDisable（别的工具写的）时，打开它才要
            needs_admin: v.keys.iter().any(|k| k.hive == Hive::Hklm && reg.get(Hive::Hklm, &k.path, LEGACY_DISABLE).ok().flatten().is_some()),
            detail: if v.detail.is_empty() { v.file.clone().unwrap_or_default() } else { v.detail },
            locations: v.keys.iter().map(KeyRef::display).collect(),
            file_types: v.types.list(),
            raw_name: None,
            foreign: false,
            custom,
            locked: false,
            missing: v.file.as_deref().is_some_and(file_gone),
            hidden_in: vec![],
            titles: Default::default(),
            menu_rows: Default::default(),
            menu_icon: None,
            cost_ms: None,
            state_failed: false,
            file: v.file,
            target,
            source,
        });
    }

    for (cl, h) in handlers {
        let Some(server) = clsid_server(&cl) else {
            continue;
        }; // 软件卸载后残留的空壳，不会出现在菜单里
        let source = source_for_file(Some(&server));
        let key_name = h.names.iter().find(|n| n.chars().count() > 1).cloned();
        let (name, raw_name) = handler_name(&cl, key_name.as_deref(), &server, &source);
        let clsid = format!("{{{}}}", cl.trim_matches(|c| c == '{' || c == '}').to_uppercase());
        let active = h.active;
        // 恢复别的工具停用的地方时要改它们所在的 hive
        let foreign_hklm = h.foreign.iter().any(|f| match f {
            Foreign::Dashed(k) => k.hive == Hive::Hklm,
            Foreign::Moved { from, .. } => from.hive == Hive::Hklm,
        });
        let target = Target::Handler { clsid: clsid.clone(), foreign: h.foreign, active };
        let enabled = !is_disabled(reg, ItemKind::ShellEx, &target);
        let blocked_hklm = reg.get(Hive::Hklm, BLOCKED, &clsid).ok().flatten().is_some();
        let foreign = !enabled && (!active || blocked_by_other(reg, &clsid));
        items.push(MenuItem {
            id: format!("shellex:{cl}"),
            name,
            kind: ItemKind::ShellEx,
            layer: Layer::Classic,
            scenes: h.scenes.into_iter().collect(),
            enabled,
            icon: None,
            submenu: false,
            extended: false,
            needs_restart: true,
            needs_admin: blocked_hklm || (!enabled && foreign_hklm),
            file: Some(server.clone()),
            detail: server.clone(),
            locations: h.locations,
            file_types: h.types.list(),
            raw_name,
            foreign,
            custom: false,
            locked: false,
            missing: file_gone(&server),
            hidden_in: vec![],
            titles: Default::default(),
            menu_rows: Default::default(),
            menu_icon: None,
            cost_ms: None,
            state_failed: false,
            target,
            source,
        });
    }
    items
}

/// Shell 扩展的名字。注册表里只有键名（常是 YunShellExt 这种代号），菜单上实际显示什么要等它运行时才知道，
/// 所以按这个顺序挑一个看得懂的：已知的系统扩展 → 像人话的键名 → 软件名 + “右键扩展” → 文件说明。
/// 第二个返回值是换掉的原名，界面上小字显示，方便对照注册表。
fn handler_name(cl: &str, key_name: Option<&str>, server: &str, source: &Source) -> (String, Option<String>) {
    let raw = |name: &str| key_name.filter(|k| *k != name).map(str::to_string);
    if let Some(&(_, zh, en)) = KNOWN_NAMES.iter().find(|(c, ..)| *c == cl) {
        let n = local(zh, en);
        return (n.to_string(), raw(n));
    }
    if let Some(k) = key_name {
        if let Some(&(_, zh, en)) = KNOWN_KEYS.iter().find(|(c, ..)| *c == k.to_lowercase()) {
            let n = local(zh, en);
            return (n.to_string(), raw(n));
        }
        let shown = clean_name(k);
        let known = !source.system && source.id != "unknown";
        if !shown.is_empty() && !looks_like_code(&shown, server) && (!known || readable_for(&shown, &source.name)) {
            return (shown, None);
        }
    }
    // CLSID 自己的说明，ATL 默认生成的 “XxxShellExt Class” 这种不算
    let readable = |n: &String| {
        let l = n.trim().to_lowercase();
        // “Doubao Context Menu”这种是写给程序员看的；Windows 自己的几个下面有对应的说法
        let dev = !source.system && (component_subject(n).is_some() || (source.id != "unknown" && !readable_for(n, &source.name)));
        !n.trim().is_empty() && !is_guid(n) && !l.ends_with(" class") && !l.ends_with(" object") && !looks_like_code(n, server) && !dev
    };
    let name = if let Some(n) = clsid_name(cl).filter(readable) {
        match KNOWN_TEXT.iter().find(|(t, ..)| *t == n.trim().to_lowercase()) {
            Some(&(_, zh, en)) => local(zh, en).to_string(),
            None => n,
        }
    } else if !source.system && source.id != "unknown" && !source.name.is_empty() {
        if chinese() {
            format!("{} 右键扩展", source.name)
        } else {
            format!("{} context menu", source.name)
        }
    } else if let Some(d) = version_info(server).map(|v| v.description).filter(readable) {
        d
    } else if let Some(k) = key_name {
        k.to_string()
    } else {
        local("未命名扩展", "Unnamed extension").to_string()
    };
    let raw_name = raw(&name);
    (name, raw_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAIDU: &str = "{499C8928-90D7-411D-8DBD-E35B92529123}";

    fn verb(name: &str, detail: &str) -> MenuItem {
        let source = Source { id: "百度网盘".into(), name: "百度网盘".into(), publisher: String::new(), icon: None, system: false };
        MenuItem {
            id: "verb:x".into(),
            name: name.into(),
            kind: ItemKind::StaticVerb,
            layer: Layer::Classic,
            scenes: vec![Scene::File],
            enabled: true,
            source,
            icon: None,
            submenu: false,
            extended: false,
            needs_restart: false,
            needs_admin: false,
            detail: detail.into(),
            locations: vec![],
            file_types: vec![],
            raw_name: None,
            foreign: false,
            file: None,
            custom: false,
            locked: false,
            missing: false,
            hidden_in: vec![],
            titles: Default::default(),
            menu_rows: Default::default(),
            menu_icon: None,
            cost_ms: None,
            state_failed: false,
            target: Target::Verbs(vec![]),
        }
    }

    #[test]
    fn verbs_run_by_a_component_use_its_title() {
        let commands = HashMap::from([(BAIDU.to_lowercase(), Command { title: "上传到百度网盘".into(), icon: Some("data:x".into()) })]);
        let mut items = [verb("baidunetdisk", BAIDU), verb("baidunetdisk", r#""C:\x\y.exe" "%1""#)];
        name_handler_verbs(&mut items, &commands);
        assert_eq!((items[0].name.as_str(), items[0].icon.as_deref(), items[0].raw_name.as_deref()), ("上传到百度网盘", Some("data:x"), Some("baidunetdisk")));
        // 自己带命令行的不归组件管，文字照旧
        assert_eq!(items[1].name, "baidunetdisk");
    }

    #[test]
    fn code_words_give_way_to_the_name_of_the_software() {
        let mut items = [verb("baidunetdisk", BAIDU), verb("上传到网盘", BAIDU), verb("Upload", BAIDU)];
        name_handler_verbs(&mut items, &HashMap::new());
        assert_eq!(items.map(|i| i.name), ["百度网盘", "上传到网盘", "Upload"]);
    }
}
