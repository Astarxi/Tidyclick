//! 把 Windows 生成的经典菜单（“显示更多选项”那一页）里的每一行，对回列表里的项。
//!
//! 生成菜单的事在 win::menuprobe 里，这里只管对账，不碰系统，所以在哪个平台上都能测。
//! - 静态命令：Windows 给每行的命令名就是注册表里的键名（CLion、git_shell…）
//! - 打包扩展：命令名是它的 CLSID
//! - Shell 扩展：没有可靠的命令名。先单独问每个扩展会加哪几行，再到整个菜单里找连着的这几行

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::lang::chinese;
use crate::model::{ClassicRow, ItemKind, MenuItem, ScanResult, Scene};

/// 单独问一个 Shell 扩展的结果
#[derive(Clone, Debug, PartialEq)]
pub enum HandlerAnswer {
    /// 它加的行（可能为空：这里它什么都不加）
    Rows(Vec<ClassicRow>),
    /// 初始化就失败了。not_implemented：它说自己根本不支持（E_NOTIMPL），资源管理器里也不会出现
    Failed { not_implemented: bool },
}

/// 一个位置问出来的全部结果
#[derive(Clone, Debug, Default)]
pub struct SceneAnswer {
    /// 平常右键的菜单
    pub normal: Option<Vec<ClassicRow>>,
    /// 按住 Shift 右键的菜单
    pub shift: Option<Vec<ClassicRow>>,
    /// 列表里的 Shell 扩展（按项的 id）单独问出来的结果
    pub handlers: HashMap<String, HandlerAnswer>,
    /// 问每个 Shell 扩展花了多少毫秒
    pub costs: HashMap<String, u32>,
    /// 由组件处理的静态命令（按项的 id），组件说自己在菜单里显示的文字
    pub titles: HashMap<String, String>,
    /// 要问的都问完了。超时、崩溃、没启动起来时为 false，可以再问一次
    pub finished: bool,
}

/// 菜单文字里的 & 表示快捷键，去掉（&& 是真的 &）；Tab 后面是快捷键提示，也不要；
/// 有的命令在文字后面带着看不见的字符（零宽空格、方向标记），也去掉
pub fn clean_label(s: &str) -> String {
    let s = s.split('\t').next().unwrap_or("");
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}') {
            continue;
        }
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

/// 右键这个位置时会不会出现：右键图片时，所有文件都有的项也会出现
pub fn in_scene(i: &MenuItem, scene: Scene) -> bool {
    i.scenes.contains(&scene) || (scene == Scene::Image && i.scenes.contains(&Scene::File))
}

/// 预览里示例对象的扩展名（报告.docx、截图.png），见 win::menuprobe
pub fn sample_ext(scene: Scene) -> &'static str {
    match scene {
        Scene::File => ".docx",
        Scene::Image => ".png",
        _ => "",
    }
}

/// 示例对象的扩展名合不合这一项（只对部分文件类型出现的项）
pub fn fits(i: &MenuItem, scene: Scene, ext: &str) -> bool {
    !matches!(scene, Scene::File | Scene::Image) || i.file_types.is_empty() || i.file_types.iter().any(|t| t == ext)
}

/// 平常的菜单和按住 Shift 的菜单合起来：多出来的行标成 extended。
/// 打包扩展的行不算：它们是后台慢慢加载的，第一次生成菜单时常常还没来，第二次（按住 Shift 那次）才有
pub fn merge_shift(normal: Vec<ClassicRow>, shift: Option<Vec<ClassicRow>>) -> Vec<ClassicRow> {
    let Some(shift) = shift else { return normal };
    let same = |a: &ClassicRow, b: &ClassicRow| a.sep == b.sep && a.label == b.label && a.verb == b.verb;
    let packaged = |r: &ClassicRow| r.verb.as_deref().is_some_and(is_clsid);
    let normal: Vec<ClassicRow> = normal.into_iter().filter(|r| !packaged(r)).collect();
    // 按住 Shift 只会多出几行，不会少；对不上（比如某个扩展这次给的文字不一样）就只用平常的
    let mut j = 0;
    let mut out = Vec::with_capacity(shift.len());
    for row in shift {
        if j < normal.len() && same(&row, &normal[j]) {
            j += 1;
            out.push(row);
        } else if packaged(&row) {
            out.push(row);
        } else {
            out.push(ClassicRow { extended: true, ..row });
        }
    }
    // 对不上时只用平常的（打包扩展那次没来就没有）
    if j == normal.len() {
        out
    } else {
        normal
    }
}

fn is_clsid(s: &str) -> bool {
    s.len() == 38 && s.starts_with('{') && s.ends_with('}')
}

/// 要直接问组件才知道菜单文字的静态命令，给出组件的 CLSID。
/// 一个组件管着好几条命令时不问：它要知道是哪一条才答得对
pub fn component_of<'a>(item: &'a MenuItem, items: &[MenuItem]) -> Option<&'a str> {
    let by = |i: &MenuItem, clsid: &str| i.kind == ItemKind::StaticVerb && i.detail.trim().eq_ignore_ascii_case(clsid);
    let clsid = item.detail.trim();
    (item.kind == ItemKind::StaticVerb && !item.source.system && is_clsid(clsid) && items.iter().filter(|i| by(i, clsid)).count() == 1).then_some(clsid)
}

/// 一行是列表里哪一项加的：先看命令名，再按 Shell 扩展单独给的文字找
pub fn attribute(scene: Scene, rows: &mut [ClassicRow], items: &[MenuItem], handlers: &HashMap<String, HandlerAnswer>) {
    let by_id: HashMap<&str, &MenuItem> = items.iter().map(|i| (i.id.as_str(), i)).collect();
    for row in rows.iter_mut().filter(|r| !r.sep) {
        let Some(verb) = row.verb.as_deref() else { continue };
        row.item = if is_clsid(verb) {
            let id = format!("pkg:{}", verb.to_lowercase());
            by_id.contains_key(id.as_str()).then_some(id)
        } else {
            let prefix = format!("verb:{}:", verb.to_lowercase());
            // 磁盘也是文件夹，登记在 Folder 上的命令右键磁盘时也有。别的位置要对得上：
            // 桌面的“新建”和 Excel 文件的“新建”命令名都是 New，不是一回事
            let here = |i: &MenuItem| in_scene(i, scene) || (scene == Scene::Drive && i.scenes.contains(&Scene::Folder));
            let mut found: Vec<&MenuItem> = items.iter().filter(|i| i.kind == ItemKind::StaticVerb && i.id.starts_with(&prefix) && here(i)).collect();
            // 同名的命令有好几个（不同的程序）时：先认这种文件的程序的（Word、Excel 都有“新建”），再认开着的
            let ext = sample_ext(scene);
            found.sort_by_key(|i| (!in_scene(i, scene), !fits(i, scene, ext), !i.enabled));
            found.first().map(|i| i.id.clone())
        };
    }
    // 先找加的行多的扩展，免得一行的短名字抢走别人的位置
    let mut order: Vec<(&String, Vec<&str>)> = handlers
        .iter()
        .filter_map(|(id, a)| match a {
            HandlerAnswer::Rows(r) => Some((id, r.iter().filter(|r| !r.sep).map(|r| r.label.as_str()).collect::<Vec<_>>())),
            HandlerAnswer::Failed { .. } => None,
        })
        .filter(|(_, labels)| !labels.is_empty())
        .collect();
    order.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(b.0)));
    for (id, labels) in order {
        // 还没认领的、不是分隔线的行
        let free: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| !r.sep && r.item.is_none()).map(|(n, _)| n).collect();
        let hit = free.windows(labels.len()).find(|w| w.iter().zip(&labels).all(|(&n, l)| rows[n].label == *l));
        if let Some(w) = hit {
            for &n in w {
                rows[n].item = Some(id.clone());
            }
        }
    }
}

/// 不在资源管理器里就什么都不加、在资源管理器里却会出现的扩展（Microsoft Defender 的“使用 Microsoft Defender 扫描”）。
/// 只有它们是这样的：别的扩展这里什么都不加，资源管理器里也不加（比如 OneDrive 只在同步的文件夹上加）
const EXPLORER_ONLY: &[&str] = &["shellex:{09a47860-11b0-4da5-afa5-26d86198a780}"];

/// 把一个位置问出来的结果记到项上，返回对过账的整个菜单（没生成出来时为 None）。
/// - Shell 扩展单独加的行存进 menu_rows，它关着、在预览里打开时用
/// - 扩展在这里什么都不加，或者说自己不支持（E_NOTIMPL），记成这里不出现（EXPLORER_ONLY 里的除外）。
///   第三方的扩展初始化就失败时不算：有的发现自己不在资源管理器里就不干活（夸克），预览里还按注册表的名字画
pub fn apply(scene: Scene, answer: SceneAnswer, items: &mut [MenuItem]) -> Option<Vec<ClassicRow>> {
    for item in items.iter_mut() {
        if let Some(title) = answer.titles.get(&item.id) {
            item.menu_rows.insert(scene, vec![ClassicRow { label: title.clone(), ..Default::default() }]);
        }
        let Some(a) = answer.handlers.get(&item.id) else { continue };
        let hides = match a {
            HandlerAnswer::Rows(rows) if rows.iter().any(|r| !r.sep) => {
                item.menu_rows.insert(scene, rows.clone());
                false
            }
            HandlerAnswer::Rows(_) => !EXPLORER_ONLY.contains(&item.id.as_str()),
            HandlerAnswer::Failed { not_implemented } => *not_implemented || item.source.system,
        };
        if hides && !item.hidden_in.contains(&scene) {
            item.hidden_in.push(scene);
        }
        item.cost_ms = item.cost_ms.max(answer.costs.get(&item.id).copied());
    }
    let mut rows = merge_shift(answer.normal?, answer.shift);
    attribute(scene, &mut rows, items, &answer.handlers);
    Some(rows)
}

/// 把问出来的结果记进这次扫描。问到了的位置换成新的，没问到的（出错、超时）还用原来的
pub fn apply_scan(answers: Vec<(Scene, SceneAnswer)>, scan: &mut ScanResult) {
    let answered: Vec<Scene> = answers.iter().filter(|(_, a)| a.normal.is_some() || !a.handlers.is_empty()).map(|(s, _)| *s).collect();
    if answered.is_empty() {
        return;
    }
    // 沿用上次的那部分（carry_over）先去掉，这些位置按这次的来
    for item in scan.items.iter_mut() {
        item.menu_rows.retain(|s, _| !answered.contains(s));
        if item.kind == ItemKind::ShellEx {
            item.hidden_in.retain(|s| !answered.contains(s));
            item.cost_ms = None;
        }
    }
    for (scene, a) in answers {
        if let Some(rows) = apply(scene, a, &mut scan.items) {
            scan.classic_rows.insert(scene, rows);
        }
    }
    claim_by_verb(scan);
    adopt_menu_text(scan);
    scan.classic_off = scan.items.iter().filter(|i| !i.enabled).map(|i| i.id.clone()).collect();
}

/// 单独问时什么都不加、在整个菜单里才加的 Windows 扩展，按它们的命令名认（图片的旋转）
const HANDLER_VERBS: &[(&str, &str)] = &[("rotate90", "shellex:{ffe2a43c-56b9-4bf5-9a79-cc6d4285608a}"), ("rotate270", "shellex:{ffe2a43c-56b9-4bf5-9a79-cc6d4285608a}")];

/// 按文字认出来的 Shell 扩展的行带着命令名，别的位置里同一个命令名的行也是它的（磁盘上的“固定到‘开始’”）。
/// 在菜单里认出来的扩展，在那个位置就不是“不出现”
fn claim_by_verb(scan: &mut ScanResult) {
    let shell_ex: HashMap<&str, &MenuItem> = scan.items.iter().filter(|i| i.kind == ItemKind::ShellEx).map(|i| (i.id.as_str(), i)).collect();
    let mut verbs: HashMap<String, String> = HANDLER_VERBS.iter().filter(|(_, id)| shell_ex.contains_key(id)).map(|(v, id)| (v.to_string(), id.to_string())).collect();
    for row in scan.classic_rows.values().flatten() {
        if let (Some(verb), Some(item)) = (&row.verb, &row.item) {
            if shell_ex.contains_key(item.as_str()) && !is_clsid(verb) {
                verbs.entry(verb.to_lowercase()).or_insert_with(|| item.clone());
            }
        }
    }
    let mut shown: Vec<(String, Scene)> = vec![];
    for (scene, rows) in scan.classic_rows.iter_mut() {
        for row in rows.iter_mut().filter(|r| !r.sep) {
            if row.item.is_none() {
                row.item = row.verb.as_ref().and_then(|v| verbs.get(&v.to_lowercase())).cloned();
            }
            if let Some(id) = row.item.as_ref().filter(|id| shell_ex.contains_key(id.as_str())) {
                shown.push((id.clone(), *scene));
            }
        }
    }
    for item in scan.items.iter_mut() {
        item.hidden_in.retain(|s| !shown.iter().any(|(id, sc)| id == &item.id && sc == s));
    }
}

/// 示例对象的名字（见 win::packaged::Samples）。菜单文字里带着它们的（“压缩为“报告.zip””）只对那个示例成立
const SAMPLE_NAMES: &[&str] = &["报告", "截图", "项目", "Report", "Photo", "Projects"];

pub(crate) fn names_sample(label: &str) -> bool {
    let quote = |c: char| "“”\"'‘’「」".contains(c);
    SAMPLE_NAMES.iter().any(|n| {
        label.match_indices(n).any(|(at, _)| {
            let next = label[at + n.len()..].chars().next();
            label[..at].chars().next_back().is_some_and(quote) || next.is_some_and(|c| c == '.' || quote(c))
        })
    })
}

/// 菜单文字当名字用时，去掉结尾的快捷键：“通过QQ发送到(Q)” → “通过QQ发送到”，“Bandizip (B)” → “Bandizip”
fn plain_label(label: &str) -> String {
    let (body, dots) = match label.trim_end_matches("...").trim_end_matches('…') {
        b if b.len() < label.len() => (b, "..."),
        b => (b, ""),
    };
    let key = body.strip_suffix(')').and_then(|b| b.rsplit_once('(')).filter(|(_, k)| k.len() == 1 && k.chars().all(|c| c.is_ascii_alphanumeric()));
    format!("{}{dots}", key.map_or(body, |(head, _)| head).trim())
}

/// 名字是拼出来的“元宝 右键扩展”，不是软件自己写的（见 win::scan 的 handler_name）
fn made_up_name(item: &MenuItem) -> bool {
    [" 右键扩展", " context menu"].iter().any(|end| item.name.strip_suffix(end) == Some(item.source.name.as_str()))
}

/// 加好几行时合成一个名字：“问问豆包 / 使用豆包提取文字”，三行以上只写第一行和总数
fn joined_labels(labels: &[String], zh: bool) -> Option<String> {
    match labels {
        [] => None,
        [one] => Some(one.clone()),
        [a, b] => Some(format!("{a} / {b}")),
        [first, rest @ ..] if zh => Some(format!("{first} 等 {} 项", rest.len() + 1)),
        [first, rest @ ..] => Some(format!("{first} and {} more", rest.len())),
    }
}

/// 名字和图标以右键菜单里真正显示的为准，对哪个软件都不用猜。
/// 第三方的 Shell 扩展、由组件处理的命令、打包扩展：每个位置都只加一行、文字又都一样时，那就是它的名字
/// （元宝的扩展 → “通过元宝打开”）。加好几行的，软件自己写的名字留着，拼出来的换成菜单里的文字；
/// 文字跟着文件变的（“压缩为“报告.zip””）还用原来的名字。
/// 静态命令的文字本来就是照注册表写的，不用改
fn adopt_menu_text(scan: &mut ScanResult) {
    for item in scan.items.iter_mut().filter(|i| !i.source.system) {
        let whole = scan.classic_rows.values().map(|rows| rows.iter().filter(|r| r.item.as_deref() == Some(item.id.as_str())).collect::<Vec<_>>());
        let own = item.menu_rows.values().map(|rows| rows.iter().filter(|r| !r.sep).collect::<Vec<_>>());
        let scenes: Vec<Vec<&ClassicRow>> = whole.chain(own).filter(|r| !r.is_empty()).collect();
        let icon = scenes.iter().flatten().find_map(|r| r.icon.clone());
        let by_component = match item.kind {
            ItemKind::ShellEx | ItemKind::Packaged => true,
            ItemKind::StaticVerb => is_clsid(item.detail.trim()),
            _ => false,
        };
        let mut labels = scenes.iter().map(|rows| match rows[..] {
            [one] if !one.label.is_empty() && !names_sample(&one.label) => Some(plain_label(&one.label)),
            _ => None,
        });
        let mut title = labels.next().flatten().filter(|first| labels.all(|l| l.as_ref() == Some(first)));
        if title.is_none() && made_up_name(item) && !scenes.iter().flatten().any(|r| names_sample(&r.label)) {
            let mut all: Vec<String> = vec![];
            for l in scenes.iter().flatten().map(|r| plain_label(&r.label)).filter(|l| !l.is_empty()) {
                if !all.contains(&l) {
                    all.push(l);
                }
            }
            title = joined_labels(&all, chinese());
        }
        if icon.is_some() {
            item.menu_icon = icon;
        }
        if let Some(title) = title.filter(|t| by_component && !t.is_empty() && *t != item.name) {
            let old = std::mem::replace(&mut item.name, title);
            // 原来的名字是拼出来的（“元宝 右键扩展”）时不用留
            if item.raw_name.is_none() && !old.contains(&item.source.name) {
                item.raw_name = Some(old);
            }
        }
    }
}

/// 新扫描先沿用上次 Windows 生成的经典菜单：生成要一两秒，这样预览不会先变回按注册表猜的样子再变回来。
/// Shell 扩展的 hidden_in、menu_rows 全是这样来的（打包扩展的 hidden_in 每次扫描都会重新问），一起沿用
pub fn carry_over(prev: &ScanResult, next: &mut ScanResult) {
    if prev.classic_rows.is_empty() {
        return;
    }
    next.classic_rows = prev.classic_rows.clone();
    next.classic_off = prev.classic_off.clone();
    let old: HashMap<&str, &MenuItem> = prev.items.iter().map(|i| (i.id.as_str(), i)).collect();
    for item in next.items.iter_mut() {
        let Some(o) = old.get(item.id.as_str()) else { continue };
        item.menu_rows = o.menu_rows.clone();
        if item.kind == ItemKind::ShellEx {
            item.hidden_in = o.hidden_in.clone();
            item.cost_ms = o.cost_ms;
        }
    }
    adopt_menu_text(next);
}

/// 交给界面的更新：整个菜单，和每一项这边问出来的东西
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassicUpdate {
    pub scanned_at: u64,
    pub classic_rows: BTreeMap<Scene, Vec<ClassicRow>>,
    pub classic_off: Vec<String>,
    pub items: Vec<ItemClassic>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemClassic {
    pub id: String,
    pub name: String,
    pub raw_name: Option<String>,
    pub menu_icon: Option<String>,
    pub hidden_in: Vec<Scene>,
    pub menu_rows: BTreeMap<Scene, Vec<ClassicRow>>,
    pub cost_ms: Option<u32>,
}

pub fn update_of(scan: &ScanResult) -> ClassicUpdate {
    ClassicUpdate {
        scanned_at: scan.scanned_at,
        classic_rows: scan.classic_rows.clone(),
        classic_off: scan.classic_off.clone(),
        items: scan
            .items
            .iter()
            .filter(|i| i.kind == ItemKind::ShellEx || !i.source.system)
            .map(|i| ItemClassic { id: i.id.clone(), name: i.name.clone(), raw_name: i.raw_name.clone(), menu_icon: i.menu_icon.clone(), hidden_in: i.hidden_in.clone(), menu_rows: i.menu_rows.clone(), cost_ms: i.cost_ms })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Layer, Source, Target};

    fn row(label: &str, verb: Option<&str>) -> ClassicRow {
        ClassicRow { label: label.into(), verb: verb.map(Into::into), ..Default::default() }
    }

    fn item(id: &str, kind: ItemKind, scenes: &[Scene], system: bool) -> MenuItem {
        MenuItem {
            id: id.into(),
            name: id.into(),
            kind,
            layer: Layer::Classic,
            scenes: scenes.to_vec(),
            enabled: true,
            source: Source { system, ..Source::unknown() },
            icon: None,
            submenu: false,
            extended: false,
            needs_restart: false,
            needs_admin: false,
            detail: String::new(),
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
            target: Target::None,
        }
    }

    #[test]
    fn labels_lose_their_accelerators() {
        assert_eq!(clean_label("打开(&O)"), "打开(O)");
        assert_eq!(clean_label("Open Git Ba&sh here"), "Open Git Bash here");
        assert_eq!(clean_label("压缩为“项目.&zip”"), "压缩为“项目.zip”");
        assert_eq!(clean_label("Tom && Jerry\tCtrl+T"), "Tom & Jerry");
        assert_eq!(clean_label("向右旋转(&T)\u{200B}\u{200B}"), "向右旋转(T)");
    }

    #[test]
    fn shift_only_rows_are_marked() {
        let normal = vec![row("打开(O)", Some("open")), row("Open Git GUI here", Some("git_gui"))];
        let shift = vec![row("打开(O)", Some("open")), row("在新进程中打开(P)", Some("opennewprocess")), row("Open Git GUI here", Some("git_gui"))];
        let merged = merge_shift(normal.clone(), Some(shift));
        assert_eq!(merged.iter().map(|r| r.extended).collect::<Vec<_>>(), [false, true, false]);
        // 打包扩展的行第一次没来、第二次才来，也不算按住 Shift 才有
        let late = vec![row("打开(O)", Some("open")), row("通过 Code 打开", Some("{1C6DF0C0-192A-4451-BE36-6A59A86A692E}")), row("Open Git GUI here", Some("git_gui"))];
        assert_eq!(merge_shift(normal.clone(), Some(late)).iter().map(|r| r.extended).collect::<Vec<_>>(), [false, false, false]);
        // 对不上时只用平常的
        let odd = vec![row("别的", None)];
        assert_eq!(merge_shift(normal.clone(), Some(odd)), normal);
    }

    #[test]
    fn names_and_icons_come_from_the_real_menu() {
        assert_eq!(plain_label("通过QQ发送到(Q)"), "通过QQ发送到");
        assert_eq!(plain_label("Bandizip (B)"), "Bandizip");
        assert_eq!(plain_label("新建压缩包 (Bandizip)(B)..."), "新建压缩包 (Bandizip)...");
        assert_eq!(plain_label("Rotate (90)"), "Rotate (90)");
        assert!(names_sample("压缩为“报告.zip”") && names_sample("Extract to \"Projects\"") && !names_sample("打开项目") && !names_sample("Report a problem") && !names_sample("Edit with Photos"));

        let software = |id: &str, kind: ItemKind, name: &str, by: &str| {
            let mut i = item(id, kind, &[Scene::File], false);
            i.name = name.into();
            i.source.name = by.into();
            i
        };
        let mut scan = ScanResult {
            items: vec![
                software("shellex:yb", ItemKind::ShellEx, "元宝 右键扩展", "元宝"),
                software("shellex:zip", ItemKind::ShellEx, "Bandizip 右键扩展", "Bandizip"),
                software("shellex:rename", ItemKind::ShellEx, "PowerRenameExt", "PowerToys"),
                software("verb:play", ItemKind::StaticVerb, "播放", "PotPlayer"),
            ],
            classic_menu: false,
            classic_lapsed: false,
            new_menu: false,
            elevated: false,
            acting_for: None,
            os: crate::model::OsInfo { build: 26100, win11: true },
            scanned_at: 1,
            notice: None,
            folder_icon: None,
            phone_scenes: vec![],
            ai_actions: false,
            desktop: None,
            sample_icons: Default::default(),
            menu_icons: Default::default(),
            open_icons: Default::default(),
            classic_rows: Default::default(),
            classic_off: vec![],
        };
        let own = |label: &str, item: &str| ClassicRow { item: Some(item.into()), icon: Some("data:icon".into()), ..row(label, None) };
        scan.items[0].menu_rows.insert(Scene::File, vec![row("通过元宝打开", None)]);
        scan.classic_rows.insert(
            Scene::File,
            vec![own("通过元宝打开", "shellex:yb"), own("压缩为“报告.zip”", "shellex:zip"), own("新建压缩包(B)...", "shellex:zip"), own("使用 PowerRename 重命名(E)", "shellex:rename"), own("播放(P)", "verb:play")],
        );
        adopt_menu_text(&mut scan);
        let names: Vec<(&str, Option<&str>)> = scan.items.iter().map(|i| (i.name.as_str(), i.raw_name.as_deref())).collect();
        assert_eq!(names, [("通过元宝打开", None), ("Bandizip 右键扩展", None), ("使用 PowerRename 重命名", Some("PowerRenameExt")), ("播放", None)]);
        assert!(scan.items.iter().all(|i| i.menu_icon.as_deref() == Some("data:icon")));
        // 再来一次不会变
        let before = scan.items.clone();
        adopt_menu_text(&mut scan);
        assert_eq!(scan.items.iter().map(|i| (&i.name, &i.raw_name)).collect::<Vec<_>>(), before.iter().map(|i| (&i.name, &i.raw_name)).collect::<Vec<_>>());
    }

    #[test]
    fn made_up_names_give_way_to_the_text_in_the_menu() {
        let software = |id: &str, name: &str, by: &str, rows: &[&str]| {
            let mut i = item(id, ItemKind::ShellEx, &[Scene::File], false);
            i.name = name.into();
            i.source.name = by.into();
            i.menu_rows.insert(Scene::File, rows.iter().map(|l| row(l, None)).collect());
            i
        };
        let mut scan = scan_of(
            vec![
                software("shellex:doubao", "豆包 右键扩展", "豆包", &["问问豆包", "使用豆包提取文字(T)"]),
                software("shellex:disk", "Disk context menu", "Disk", &["Upload", "Sync", "Share"]),
                software("shellex:zip", "Bandizip 右键扩展", "Bandizip", &["压缩为“报告.zip”", "新建压缩包(B)..."]),
                software("shellex:own", "Bandizip 右键扩展", "别的软件", &["甲", "乙"]),
            ],
            1,
        );
        adopt_menu_text(&mut scan);
        let more = if chinese() { "Upload 等 3 项" } else { "Upload and 2 more" };
        let names = |s: &ScanResult| s.items.iter().map(|i| (i.name.clone(), i.raw_name.clone())).collect::<Vec<_>>();
        let got = names(&scan);
        assert_eq!(got.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["问问豆包 / 使用豆包提取文字", more, "Bandizip 右键扩展", "Bandizip 右键扩展"]);
        assert!(got.iter().all(|(_, raw)| raw.is_none()));
        // 再来一次不会变
        adopt_menu_text(&mut scan);
        assert_eq!(names(&scan), got);
        assert_eq!(joined_labels(&["甲".into(), "乙".into(), "丙".into()], true).as_deref(), Some("甲 等 3 项"));
    }

    #[test]
    fn a_command_from_another_place_is_not_borrowed() {
        let items = vec![
            item("verb:new:c:\\office16\\excel.exe", ItemKind::StaticVerb, &[Scene::File], false),
            item("verb:play:c:\\player.exe", ItemKind::StaticVerb, &[Scene::Folder], false),
        ];
        let owner = |scene: Scene, verb: &str| {
            let mut rows = vec![row("命令", Some(verb))];
            attribute(scene, &mut rows, &items, &HashMap::new());
            rows[0].item.clone()
        };
        // 桌面的“新建”不是 Excel 文件的“新建”
        assert_eq!(owner(Scene::Background, "New"), None);
        assert_eq!(owner(Scene::File, "New").as_deref(), Some(items[0].id.as_str()));
        // 磁盘也是文件夹
        assert_eq!(owner(Scene::Drive, "play").as_deref(), Some(items[1].id.as_str()));
        assert_eq!(owner(Scene::Background, "play"), None);
    }

    #[test]
    fn rows_are_matched_to_items() {
        let items = vec![
            item("verb:git_gui:c:\\git\\git-gui.exe", ItemKind::StaticVerb, &[Scene::Folder], false),
            item("pkg:{d28d30e7-17f3-41d9-93f0-9bae6dc4884b}", ItemKind::Packaged, &[Scene::Folder], false),
            item("shellex:{5b69a6b4-393b-459c-8ebb-214237a9e7ac}", ItemKind::ShellEx, &[Scene::Folder], false),
            item("shellex:{f81e9010-6ea4-11ce-a7ff-00aa003ca9f6}", ItemKind::ShellEx, &[Scene::Folder], true),
        ];
        let mut rows = vec![
            row("打开(O)", Some("open")),
            row("Open Git GUI here", Some("git_gui")),
            row("Open project in ChatGPT", Some("{D28D30E7-17F3-41D9-93F0-9BAE6DC4884B}")),
            row("压缩为“项目.zip”", None),
            row("压缩为“项目.7z”", None),
            ClassicRow::separator(),
            row("授予访问权限(G)", Some("Windows.Share")),
        ];
        let handlers = HashMap::from([
            ("shellex:{5b69a6b4-393b-459c-8ebb-214237a9e7ac}".to_string(), HandlerAnswer::Rows(vec![row("压缩为“项目.zip”", None), row("压缩为“项目.7z”", None)])),
            ("shellex:{f81e9010-6ea4-11ce-a7ff-00aa003ca9f6}".to_string(), HandlerAnswer::Rows(vec![ClassicRow::separator(), row("授予访问权限(G)", None)])),
        ]);
        attribute(Scene::Folder, &mut rows, &items, &handlers);
        let got: Vec<Option<&str>> = rows.iter().map(|r| r.item.as_deref()).collect();
        assert_eq!(
            got,
            [
                None,
                Some("verb:git_gui:c:\\git\\git-gui.exe"),
                Some("pkg:{d28d30e7-17f3-41d9-93f0-9bae6dc4884b}"),
                Some("shellex:{5b69a6b4-393b-459c-8ebb-214237a9e7ac}"),
                Some("shellex:{5b69a6b4-393b-459c-8ebb-214237a9e7ac}"),
                None,
                Some("shellex:{f81e9010-6ea4-11ce-a7ff-00aa003ca9f6}"),
            ]
        );
    }

    fn scan_of(items: Vec<MenuItem>, at: u64) -> ScanResult {
        ScanResult {
            items,
            classic_menu: false,
            classic_lapsed: false,
            new_menu: false,
            elevated: false,
            acting_for: None,
            os: crate::model::OsInfo { build: 26100, win11: true },
            scanned_at: at,
            notice: None,
            folder_icon: None,
            phone_scenes: vec![],
            ai_actions: false,
            desktop: None,
            sample_icons: Default::default(),
            menu_icons: Default::default(),
            open_icons: Default::default(),
            classic_rows: Default::default(),
            classic_off: vec![],
        }
    }

    #[test]
    fn a_new_scan_keeps_the_last_menu_until_windows_generates_a_new_one() {
        let enc = || item("shellex:encryption", ItemKind::ShellEx, &[Scene::Folder, Scene::File], true);
        let mut first = scan_of(vec![enc()], 1);
        let answer = |rows: Vec<ClassicRow>| SceneAnswer { normal: Some(rows), shift: None, handlers: HashMap::from([("shellex:encryption".to_string(), HandlerAnswer::Rows(vec![]))]), ..Default::default() };
        apply_scan(vec![(Scene::Folder, answer(vec![row("打开(O)", Some("open"))]))], &mut first);
        assert_eq!(first.items[0].hidden_in, [Scene::Folder]);

        // 下一次扫描：扫描本身不知道这些，先沿用
        let mut next = scan_of(vec![enc()], 2);
        next.items[0].enabled = false;
        carry_over(&first, &mut next);
        assert_eq!(next.classic_rows[&Scene::Folder].len(), 1);
        assert_eq!(next.items[0].hidden_in, [Scene::Folder]);
        assert!(next.classic_off.is_empty());

        // 新的生成好了：问到的位置按新的来，记下生成时关着的项
        let mut file_answer = answer(vec![row("打开(O)", Some("open")), row("加密", None)]);
        file_answer.handlers.insert("shellex:encryption".into(), HandlerAnswer::Rows(vec![row("加密", None)]));
        apply_scan(vec![(Scene::File, file_answer)], &mut next);
        assert_eq!(next.items[0].hidden_in, [Scene::Folder]);
        assert_eq!(next.classic_rows.len(), 2);
        assert_eq!(next.classic_off, ["shellex:encryption"]);
        // 什么都没问到时不动
        apply_scan(vec![], &mut next);
        assert_eq!(next.classic_rows.len(), 2);
    }

    #[test]
    fn rows_are_also_claimed_by_their_command_names() {
        let rotate = "shellex:{ffe2a43c-56b9-4bf5-9a79-cc6d4285608a}";
        let pin = "shellex:pin";
        let mut scan = scan_of(vec![item(rotate, ItemKind::ShellEx, &[Scene::Image], true), item(pin, ItemKind::ShellEx, &[Scene::Folder], true)], 1);
        let verb = |label: &str, verb: &str| ClassicRow { label: label.into(), verb: Some(verb.into()), ..Default::default() };
        let image = SceneAnswer { normal: Some(vec![verb("向右旋转(T)", "rotate90")]), shift: None, handlers: HashMap::from([(rotate.to_string(), HandlerAnswer::Rows(vec![]))]), ..Default::default() };
        let folder = SceneAnswer { normal: Some(vec![verb("固定到“开始”(P)", "PinToStartScreen")]), shift: None, handlers: HashMap::from([(pin.to_string(), HandlerAnswer::Rows(vec![row("固定到“开始”(P)", None)]))]), ..Default::default() };
        let drive = SceneAnswer { normal: Some(vec![verb("固定到“开始”(P)", "PinToStartScreen")]), ..Default::default() };
        apply_scan(vec![(Scene::Image, image), (Scene::Folder, folder), (Scene::Drive, drive)], &mut scan);
        assert_eq!(scan.classic_rows[&Scene::Image][0].item.as_deref(), Some(rotate));
        assert!(scan.items[0].hidden_in.is_empty());
        assert_eq!(scan.classic_rows[&Scene::Drive][0].item.as_deref(), Some(pin));
    }

    #[test]
    fn the_slowest_place_counts_as_the_time_an_extension_takes() {
        let costs = |ms: u32| SceneAnswer {
            normal: Some(vec![]),
            handlers: HashMap::from([("shellex:pan".to_string(), HandlerAnswer::Rows(vec![row("上传", None)]))]),
            costs: HashMap::from([("shellex:pan".to_string(), ms)]),
            ..Default::default()
        };
        let mut scan = scan_of(vec![item("shellex:pan", ItemKind::ShellEx, &[Scene::File, Scene::Folder], false)], 1);
        apply_scan(vec![(Scene::File, costs(12)), (Scene::Folder, costs(240))], &mut scan);
        assert_eq!(scan.items[0].cost_ms, Some(240));
        // 下一次扫描先沿用，量到新的就换成新的，不和旧的比大小
        let mut next = scan_of(vec![item("shellex:pan", ItemKind::ShellEx, &[Scene::File, Scene::Folder], false)], 2);
        carry_over(&scan, &mut next);
        assert_eq!(next.items[0].cost_ms, Some(240));
        apply_scan(vec![(Scene::File, costs(9)), (Scene::Folder, costs(8))], &mut next);
        assert_eq!(next.items[0].cost_ms, Some(9));
    }

    #[test]
    fn a_command_run_by_a_component_is_named_by_what_the_component_says() {
        let command = |id: &str, name: &str, clsid: &str| {
            let mut i = item(id, ItemKind::StaticVerb, &[Scene::File], false);
            i.name = name.into();
            i.detail = clsid.into();
            i
        };
        let editor = || command("verb:anycode", "Notepad++ Context menu", "{B298D29A-A6ED-11DE-BA8C-A68E55D89593}");
        // 一个组件管着两条命令：不告诉它是哪一条，它给的文字说不准是谁的
        let shared = "{11111111-A6ED-11DE-BA8C-A68E55D89593}";
        let mut scan = scan_of(vec![editor(), command("verb:up", "Upload", shared), command("verb:down", "Download", shared)], 1);
        assert!(component_of(&scan.items[0], &scan.items).is_some());
        assert_eq!(component_of(&scan.items[1], &scan.items), None);

        let title = |t: &str| SceneAnswer { normal: Some(vec![]), titles: HashMap::from([("verb:anycode".to_string(), t.to_string())]), ..Default::default() };
        apply_scan(vec![(Scene::File, title("Edit with Notepad++"))], &mut scan);
        assert_eq!((scan.items[0].name.as_str(), scan.items[0].raw_name.as_deref()), ("Edit with Notepad++", Some("Notepad++ Context menu")));
        assert!(scan.items[0].hidden_in.is_empty());

        // 应用改动后重新扫描，名字不会先变回去
        let mut next = scan_of(vec![editor()], 2);
        carry_over(&scan, &mut next);
        assert_eq!(next.items[0].name, "Edit with Notepad++");
    }

    #[test]
    fn silent_handlers_are_hidden_except_the_ones_that_only_work_in_explorer() {
        let defender = EXPLORER_ONLY[0];
        let mut items = vec![
            item("shellex:encryption", ItemKind::ShellEx, &[Scene::Folder], true),
            item(defender, ItemKind::ShellEx, &[Scene::Folder], false),
            item("shellex:onedrive", ItemKind::ShellEx, &[Scene::Folder], false),
            item("shellex:baidu", ItemKind::ShellEx, &[Scene::Folder], false),
            item("shellex:quark", ItemKind::ShellEx, &[Scene::Folder], false),
            item("shellex:workfolders", ItemKind::ShellEx, &[Scene::Folder], true),
        ];
        let answer = SceneAnswer {
            normal: Some(vec![row("上传到百度网盘", None)]),
            shift: None,
            handlers: HashMap::from([
                ("shellex:encryption".to_string(), HandlerAnswer::Rows(vec![])),
                (defender.to_string(), HandlerAnswer::Rows(vec![])),
                ("shellex:onedrive".to_string(), HandlerAnswer::Rows(vec![])),
                ("shellex:baidu".to_string(), HandlerAnswer::Rows(vec![row("上传到百度网盘", None)])),
                ("shellex:quark".to_string(), HandlerAnswer::Failed { not_implemented: false }),
                ("shellex:workfolders".to_string(), HandlerAnswer::Failed { not_implemented: false }),
            ]),
            ..Default::default()
        };
        let rows = apply(Scene::Folder, answer, &mut items).unwrap();
        assert_eq!(items.iter().map(|i| i.hidden_in.contains(&Scene::Folder)).collect::<Vec<_>>(), [true, false, true, false, false, true]);
        assert_eq!(items[3].menu_rows[&Scene::Folder].len(), 1);
        assert_eq!(rows[0].item.as_deref(), Some("shellex:baidu"));
    }
}
