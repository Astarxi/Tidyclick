//! 扫描“新建”子菜单：HKCR\.xxx\ShellNew，或者 .xxx\<ProgID>\ShellNew。
//! 关闭时把 ShellNew 键改名为 -ShellNew（见 engine::toggle_ops）。ContextMenuManager 也是这么做的，
//! 所以在那边关掉的，这里显示为已关闭，也能重新打开。

use std::collections::BTreeMap;

use winreg::RegKey;

use crate::engine::is_disabled;
use crate::model::{ItemKind, KeyRef, Layer, MenuItem, Scene, Source, Target};
use crate::ops::{Hive, Registry};
use crate::win::fileinfo::{clean_label, clsid_server, file_from_command, icon_data_url, parse_icon_spec, resolve_indirect, slug, source_for_file};
use crate::win::reg::{get_str, has_value, open};

/// ShellNew 键里有这些值之一，才会出现在“新建”里
const EFFECT: &[&str] = &["NullFile", "Data", "FileName", "Directory", "Command"];

/// Software\Classes 下某个键的字符串值，当前用户的优先
fn class_str(path: &str, name: &str) -> Option<String> {
    [Hive::Hkcu, Hive::Hklm]
        .iter()
        .find_map(|h| open(*h, &format!(r"Software\Classes\{path}")).and_then(|k| get_str(&k, name)))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 显示用的文字：@shell32.dll,-30397 这类间接字符串先解析
fn text(s: Option<String>) -> Option<String> {
    s.map(|s| clean_label(&resolve_indirect(&s))).filter(|s| !s.is_empty())
}

/// 打开这种文件的程序，用来判断是哪个软件加的
fn source_for_progid(progid: &str) -> Source {
    let command = format!(r"{progid}\shell\open\command");
    if let Some(f) = class_str(&command, "").as_deref().and_then(file_from_command) {
        return source_for_file(Some(&f));
    }
    let clsid = class_str(&command, "DelegateExecute").or_else(|| class_str(&format!(r"{progid}\CLSID"), ""));
    if let Some(f) = clsid.as_deref().and_then(clsid_server) {
        return source_for_file(Some(&f));
    }
    // 应用商店的应用
    let app = format!(r"{progid}\Application");
    if let Some(name) = text(class_str(&app, "ApplicationName")) {
        let publisher = text(class_str(&app, "ApplicationCompany")).unwrap_or_default();
        return Source { id: slug(&name), name, publisher, icon: None, system: false };
    }
    Source::unknown()
}

/// key（位于 parent）下面有效的 ShellNew / -ShellNew 子键，返回它们的完整路径
fn shell_new_keys(hive: Hive, parent: &str, key: &RegKey) -> Vec<String> {
    let mut out = Vec::new();
    for sub in key.enum_keys().flatten() {
        if !sub.eq_ignore_ascii_case("ShellNew") && !sub.eq_ignore_ascii_case("-ShellNew") {
            continue;
        }
        let path = format!(r"{parent}\{sub}");
        if open(hive, &path).is_some_and(|k| EFFECT.iter().any(|v| has_value(&k, v))) {
            out.push(path);
        }
    }
    out
}

pub fn scan_shell_new(reg: &dyn Registry) -> Vec<MenuItem> {
    // 所有扩展名，两边合起来，大小写不分
    let mut exts: BTreeMap<String, String> = BTreeMap::new();
    for hive in [Hive::Hkcu, Hive::Hklm] {
        if let Some(k) = open(hive, r"Software\Classes") {
            for n in k.enum_keys().flatten() {
                if n.starts_with('.') && n.len() <= 32 {
                    exts.entry(n.to_lowercase()).or_insert(n);
                }
            }
        }
    }

    let mut items = Vec::new();
    for (lower, ext) in exts {
        // 扩展名有上千个，先用最少的注册表读取找出有 ShellNew 的，再去读名字、图标
        let base = format!(r"Software\Classes\{ext}");
        let keys: Vec<(Hive, RegKey)> = [Hive::Hkcu, Hive::Hklm].into_iter().filter_map(|h| open(h, &base).map(|k| (h, k))).collect();
        let Some(progid) = keys.iter().find_map(|(_, k)| get_str(k, "")).map(|s| s.trim().to_string()).filter(|p| !p.is_empty() && p.len() <= 255) else { continue };

        let mut parents: Vec<KeyRef> = Vec::new();
        let mut found: Vec<(Hive, String)> = Vec::new();
        for (hive, k) in &keys {
            // ShellNew 可能在 .xxx\<ProgID>\ 下，也可能直接在 .xxx\ 下
            let nested = format!(r"{base}\{progid}");
            let mut here = open(*hive, &nested).map(|pk| shell_new_keys(*hive, &nested, &pk)).unwrap_or_default();
            let direct = shell_new_keys(*hive, &base, k);
            if !here.is_empty() {
                parents.push(KeyRef { hive: *hive, path: nested });
            }
            if !direct.is_empty() {
                parents.push(KeyRef { hive: *hive, path: base.clone() });
            }
            here.extend(direct);
            found.extend(here.into_iter().map(|p| (*hive, p)));
        }
        // 第一个有效的 ShellNew（或 -ShellNew）键，名字和图标从这里读
        let Some((hive, path)) = found.first().cloned() else { continue };
        // 和资源管理器一样：文件类型没有名字的不显示
        let Some(type_name) = text(class_str(&progid, "FriendlyTypeName")).or_else(|| text(class_str(&progid, ""))) else { continue };
        let locations: Vec<String> = found.iter().map(|(h, p)| format!(r"{}\{p}", h.full_name())).collect();
        let key = open(hive, &path);

        // 菜单上的名字：ShellNew 自己的 MenuText（只认间接字符串，和资源管理器一样），否则是文件类型的名字
        let name = key.as_ref().and_then(|k| get_str(k, "MenuText")).filter(|s| s.starts_with('@')).and_then(|s| text(Some(s))).unwrap_or(type_name);
        let icon = key
            .as_ref()
            .and_then(|k| get_str(k, "IconPath"))
            .or_else(|| class_str(&format!(r"{progid}\DefaultIcon"), ""))
            .filter(|s| !s.contains("%1"))
            .map(|s| parse_icon_spec(&s))
            .and_then(|(p, i)| icon_data_url(&p, i));
        let needs_admin = parents.iter().any(|p| p.hive == Hive::Hklm);
        let target = Target::ShellNew(parents);
        let enabled = !is_disabled(reg, ItemKind::ShellNew, &target);
        items.push(MenuItem {
            id: format!("new:{lower}"),
            name,
            kind: ItemKind::ShellNew,
            layer: Layer::Classic,
            scenes: vec![Scene::New],
            enabled,
            source: source_for_progid(&progid),
            icon,
            submenu: false,
            extended: false,
            needs_restart: true,
            needs_admin,
            detail: format!("{lower} · {progid}"),
            locations,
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
            target,
        });
    }
    items
}
