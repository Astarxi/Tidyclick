//! 把扫描、开关、快照、撤销串起来。和平台无关：Windows 上接真实注册表，测试里接内存注册表。
//!
//! 每次写注册表分三步：先把要写的内容记进历史文件的 journal 并存盘，再写注册表，
//! 最后把新的历史和清空的 journal 一起存盘。中途退出的话，下次扫描时按 journal 退回去。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::classic::{self, ClassicUpdate};
use crate::custom::{self, CustomSpec};
use crate::error::{Error, Result};
use crate::history::{new_id, now_ms, Baseline, ChangeAction, ChangeRecord, HistoryStore, Journal, Snapshot, SnapshotKind, SnapshotView, COVERAGE};
use crate::model::{ApplyRequest, Foreign, ItemKind, KeyRef, MenuItem, ScanResult, Scene, Target};
use crate::ops::{apply_ops, create_keys_ops, delete_tree_ops, inverse_all, move_tree_ops, Data, Hive, Op, Registry};

/// 被屏蔽的 Shell 扩展列表。HKCU 下的对当前用户生效，不需要管理员权限。
pub const BLOCKED: &str = r"Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked";
/// 画 Win11 新菜单的两个组件。在 HKCU 给它们建空的 InprocServer32，资源管理器就画不出新菜单，直接显示经典菜单。
/// 前一个是 Win11 一开始就有的；后一个是 2026 年 11 月的更新（KB5132061）带来的新版菜单，只盖住前一个就不管用了
pub const MENU_CLSIDS: [&str; 2] =
    [r"Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}", r"Software\Classes\CLSID\{51668040-5e31-4023-bbe3-149163bd80f1}"];
pub const LEGACY_DISABLE: &str = "LegacyDisable";
/// 我们写进 Blocked 的值以它开头，用来分辨是不是别的工具屏蔽的
const BLOCK_MARK: &str = "Tidyclick";
/// 上次的扫描结果，和历史文件放在一起。下次打开时先显示它，后台再重新扫描
pub const SCAN_CACHE: &str = "scan-cache.json";

/// 让 Windows 生成经典菜单的办法（见 win::menuprobe）。要一两秒，所以不在扫描里做，扫描完了另外跑。
/// 第二个参数是只问哪几个位置，None 是全部
pub type MenuProber = std::sync::Arc<dyn Fn(&[MenuItem], Option<&[Scene]>) -> Vec<(Scene, classic::SceneAnswer)> + Send + Sync>;

pub trait Platform: Send {
    fn scan(&self, reg: &dyn Registry) -> Result<ScanResult>;
    /// 没有（不是 Windows、测试里、以别的账户运行时）就不生成，预览按注册表猜
    fn menu_prober(&self) -> Option<MenuProber> {
        None
    }
    fn elevated(&self) -> bool;
    fn restart_explorer(&self) -> Result<()>;
    /// 通知资源管理器文件关联变了，让静态命令的改动立即生效
    fn notify_changed(&self) {}
}

pub struct ClassicJob {
    scanned_at: u64,
    items: Vec<MenuItem>,
    prober: MenuProber,
}

pub struct ClassicDone {
    scanned_at: u64,
    answers: Vec<(Scene, classic::SceneAnswer)>,
}

impl ClassicJob {
    pub fn scanned_at(&self) -> u64 {
        self.scanned_at
    }

    pub fn run(&self) -> ClassicDone {
        ClassicDone { scanned_at: self.scanned_at, answers: (self.prober)(&self.items, None) }
    }

    /// 有的位置没问完就再问一次，只问那几个。都问完了，或者再问也没问到更多时为 None。
    /// 刚换上新版后的第一次，各软件的扩展都要从头加载，有的位置会等不到，再问时就快了。
    /// 只多问这一次：一直卡住的扩展再问多少次也一样
    pub fn retry(&self, mut done: ClassicDone) -> Option<ClassicDone> {
        let missing: Vec<Scene> = done.answers.iter().filter(|(_, a)| !a.finished).map(|(s, _)| *s).collect();
        if missing.is_empty() {
            return None;
        }
        let mut more = false;
        for (scene, again) in (self.prober)(&self.items, Some(&missing)) {
            // 还是没问完时，留着问到得多的那次
            if let Some((_, first)) = done.answers.iter_mut().find(|(s, a)| *s == scene && (again.finished || (a.normal.is_none() && again.normal.is_some()))) {
                *first = again;
                more = true;
            }
        }
        more.then_some(done)
    }
}

pub struct Engine {
    reg: Box<dyn Registry + Send>,
    platform: Box<dyn Platform>,
    pub store: HistoryStore,
    last: Option<ScanResult>,
    /// 有改动要重启资源管理器才生效，但还没重启
    restart_pending: bool,
    /// 扫描结果存在哪（见 SCAN_CACHE）
    cache: Option<PathBuf>,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub scan: ScanResult,
    pub history: Vec<SnapshotView>,
    pub restart_pending: bool,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyOutcome {
    #[serde(flatten)]
    pub state: State,
    pub snapshot_id: String,
    pub restarted: bool,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOutcome {
    #[serde(flatten)]
    pub state: State,
    pub snapshot_id: String,
    pub count: usize,
}

/// 把 CLSID 加进或移出 Shell Extensions\Blocked
fn block_ops(reg: &dyn Registry, clsid: &str, name: &str, enable: bool) -> Result<Vec<Op>> {
    let mut ops = Vec::new();
    if enable {
        // 两处都可能被屏蔽：我们自己写的在 HKCU，别的工具或管理员写的在 HKLM
        for hive in [Hive::Hkcu, Hive::Hklm] {
            if let Some(before) = reg.get(hive, BLOCKED, clsid)? {
                ops.push(Op::Value { hive, path: BLOCKED.into(), name: clsid.to_string(), before: Some(before), after: None });
            }
        }
    } else if reg.get(Hive::Hkcu, BLOCKED, clsid)?.is_none() && reg.get(Hive::Hklm, BLOCKED, clsid)?.is_none() {
        ops.extend(create_keys_ops(reg, Hive::Hkcu, BLOCKED, 6)?);
        ops.push(Op::Value {
            hive: Hive::Hkcu,
            path: BLOCKED.into(),
            name: clsid.to_string(),
            before: None,
            after: Some(Data::Sz(format!("{BLOCK_MARK}: {name}"))),
        });
    }
    Ok(ops)
}

/// 把别的工具停用的一处恢复原样
fn restore_foreign_ops(reg: &dyn Registry, f: &Foreign) -> Result<Vec<Op>> {
    match f {
        Foreign::Dashed(k) => {
            let before = reg.get(k.hive, &k.path, "")?;
            let undash = |s: &str| s.trim_start().strip_prefix('-').map(|v| v.trim().to_string());
            let after = match &before {
                Some(Data::Sz(s)) => undash(s).map(Data::Sz),
                Some(Data::ExpandSz(s)) => undash(s).map(Data::ExpandSz),
                _ => None,
            };
            Ok(match after {
                Some(a) => vec![Op::Value { hive: k.hive, path: k.path.clone(), name: String::new(), before, after: Some(a) }],
                None => vec![],
            })
        }
        Foreign::Moved { from, to } => {
            if reg.key_exists(from.hive, &from.path)? && !reg.key_exists(from.hive, to)? {
                move_tree_ops(reg, from.hive, &from.path, to)
            } else {
                Ok(vec![])
            }
        }
    }
}

/// 被别的工具或管理员加进了 Blocked（不是我们写的）
pub fn blocked_by_other(reg: &dyn Registry, clsid: &str) -> bool {
    [Hive::Hkcu, Hive::Hklm].iter().any(|h| match reg.get(*h, BLOCKED, clsid) {
        Ok(Some(d)) => !d.as_str().is_some_and(|s| s.starts_with(BLOCK_MARK)),
        _ => false,
    })
}

const SHELL_NEW: &str = "ShellNew";
const SHELL_NEW_OFF: &str = "-ShellNew";

/// 开或关一个菜单项要写哪些注册表值
pub fn toggle_ops(reg: &dyn Registry, item: &MenuItem, enable: bool) -> Result<Vec<Op>> {
    let mut ops = Vec::new();
    match &item.target {
        Target::Verbs(keys) => ops.extend(verb_ops(reg, keys, enable)?),
        Target::Clsid(clsid) => ops.extend(block_ops(reg, clsid, &item.name, enable)?),
        Target::Handler { clsid, foreign, .. } => {
            ops.extend(block_ops(reg, clsid, &item.name, enable)?);
            // 关闭一律用 Blocked；打开时把别的工具停用的地方也恢复，菜单里才真的会出现
            if enable {
                for f in foreign {
                    ops.extend(restore_foreign_ops(reg, f)?);
                }
            }
        }
        Target::ShellNew(parents) => {
            for p in parents {
                let on = format!(r"{}\{SHELL_NEW}", p.path);
                let off = format!(r"{}\{SHELL_NEW_OFF}", p.path);
                match (enable, reg.key_exists(p.hive, &on)?, reg.key_exists(p.hive, &off)?) {
                    (true, false, true) => ops.extend(move_tree_ops(reg, p.hive, &off, &on)?),
                    (false, true, false) => ops.extend(move_tree_ops(reg, p.hive, &on, &off)?),
                    (false, true, true) => {
                        return Err(Error::Unsupported(format!("「{}」在 {}\\{} 下有 ShellNew 和 -ShellNew 两份，请先手动删掉一份", item.name, p.hive.full_name(), p.path)));
                    }
                    _ => {}
                }
            }
        }
        Target::File(path) => {
            let hidden = reg.file_hidden(path)?.ok_or_else(|| Error::NotFound(format!("「{}」的文件已经不在了，请重新扫描", item.name)))?;
            // 隐藏 = 关闭
            if hidden == enable {
                ops.push(Op::Hidden { path: path.clone(), before: hidden, after: !enable });
            }
        }
        Target::None if item.locked => return Err(Error::Unsupported(format!("「{}」是应用自带的，Windows 没有提供关闭它的方法", item.name))),
        Target::None => return Err(Error::Unsupported(format!("「{}」暂时不能开关", item.name))),
    }
    Ok(ops)
}

/// 静态命令的开关。关闭一律写在当前用户下：系统级（HKLM）的命令，在 HKCU 的同一位置建一个只有
/// LegacyDisable 的键就能隐藏（合并视图里它的名字和命令仍来自 HKLM），不用管理员权限，也只影响当前用户。
/// CI 里在 Windows Server 2022 和 2025 上对着真实的右键菜单验证过（tests/real_registry.rs）。
fn verb_ops(reg: &dyn Registry, keys: &[KeyRef], enable: bool) -> Result<Vec<Op>> {
    let mut ops = Vec::new();
    // 每个位置只写一次；real：当前用户下本来就有这条命令（不是我们为了隐藏它建的键）
    let mut paths: Vec<(&str, bool)> = Vec::new();
    // 几个位置共用的上级键（比如 Directory）只建一次，撤销时才不会删两遍
    let mut created = HashSet::new();
    for k in keys {
        match paths.iter_mut().find(|(p, _)| p.eq_ignore_ascii_case(&k.path)) {
            Some(e) => e.1 |= k.hive == Hive::Hkcu,
            None => paths.push((&k.path, k.hive == Hive::Hkcu)),
        }
    }
    for (path, real) in paths {
        match (enable, reg.get(Hive::Hkcu, path, LEGACY_DISABLE)?) {
            (true, Some(_)) if !real && is_user_override(reg, path)? => ops.extend(remove_override_ops(reg, path)?),
            (true, Some(before)) => ops.push(Op::Value { hive: Hive::Hkcu, path: path.into(), name: LEGACY_DISABLE.into(), before: Some(before), after: None }),
            (false, None) => {
                if !real {
                    let keys = create_keys_ops(reg, Hive::Hkcu, path, 1)?;
                    ops.extend(keys.into_iter().filter(|op| !matches!(op, Op::Key { path, .. } if !created.insert(path.to_lowercase()))));
                }
                ops.push(Op::Value { hive: Hive::Hkcu, path: path.into(), name: LEGACY_DISABLE.into(), before: None, after: Some(Data::Sz(String::new())) });
            }
            _ => {}
        }
    }
    // 系统级那份上的 LegacyDisable 是别的工具或旧版 Tidyclick 写的：打开时一并删掉，这一步要管理员权限
    if enable {
        for k in keys.iter().filter(|k| k.hive == Hive::Hklm) {
            if let Some(before) = reg.get(Hive::Hklm, &k.path, LEGACY_DISABLE)? {
                ops.push(Op::Value { hive: Hive::Hklm, path: k.path.clone(), name: LEGACY_DISABLE.into(), before: Some(before), after: None });
            }
        }
    }
    Ok(ops)
}

/// 当前用户下这个键只是为了隐藏系统级的同名命令建的：只有 LegacyDisable，没有子键
pub fn is_user_override(reg: &dyn Registry, path: &str) -> Result<bool> {
    let values = reg.values(Hive::Hkcu, path)?;
    Ok(!values.is_empty() && values.iter().all(|(n, _)| n.eq_ignore_ascii_case(LEGACY_DISABLE)) && reg.subkeys(Hive::Hkcu, path)?.is_empty())
}

/// 删掉为隐藏而建的键，连同只剩它一个的上级键（Software\Classes 本身不动）
fn remove_override_ops(reg: &dyn Registry, path: &str) -> Result<Vec<Op>> {
    let mut ops = delete_tree_ops(reg, Hive::Hkcu, path)?;
    let mut child = path.to_string();
    while let Some((parent, _)) = child.rsplit_once('\\') {
        let parent = parent.to_string();
        if parent.split('\\').count() < 3 || !reg.values(Hive::Hkcu, &parent)?.is_empty() || reg.subkeys(Hive::Hkcu, &parent)?.len() != 1 {
            break;
        }
        ops.push(Op::Key { hive: Hive::Hkcu, path: parent.clone(), before: true, after: false });
        child = parent;
    }
    Ok(ops)
}

/// Win11 默认显示经典菜单的开关。两个组件总是一起盖住：还没装那次更新的电脑上，后一个现在没有用，更新以后就有用了
pub fn classic_ops(reg: &dyn Registry, on: bool) -> Result<Vec<Op>> {
    let mut ops = Vec::new();
    // 两个键的上级（Software\Classes\CLSID）只建一次，撤销时才不会删两遍
    let mut created = HashSet::new();
    for clsid in MENU_CLSIDS {
        if !on {
            ops.extend(delete_tree_ops(reg, Hive::Hkcu, clsid)?);
            continue;
        }
        let inproc = format!(r"{clsid}\InprocServer32");
        let keys = create_keys_ops(reg, Hive::Hkcu, &inproc, 4)?;
        ops.extend(keys.into_iter().filter(|op| !matches!(op, Op::Key { path, .. } if !created.insert(path.to_lowercase()))));
        let before = reg.get(Hive::Hkcu, &inproc, "")?;
        if before != Some(Data::Sz(String::new())) {
            ops.push(Op::Value { hive: Hive::Hkcu, path: inproc, name: String::new(), before, after: Some(Data::Sz(String::new())) });
        }
    }
    Ok(ops)
}

/// 右键是不是直接显示经典菜单。new_menu：这台电脑已经换上了 2026 年 11 月的新版菜单（见 win::new_menu）
pub fn classic_enabled(reg: &dyn Registry, new_menu: bool) -> bool {
    covered(reg, MENU_CLSIDS[0]) && (!new_menu || covered(reg, MENU_CLSIDS[1]))
}

/// 以前设成了默认显示经典菜单，换上新版菜单后不管用了：旧版 Tidyclick 和网上流传的办法都只盖住前一个组件
pub fn classic_lapsed(reg: &dyn Registry, new_menu: bool) -> bool {
    new_menu && covered(reg, MENU_CLSIDS[0]) && !covered(reg, MENU_CLSIDS[1])
}

fn covered(reg: &dyn Registry, clsid: &str) -> bool {
    reg.key_exists(Hive::Hkcu, &format!(r"{clsid}\InprocServer32")).unwrap_or(false)
}

fn title_for(changes: &[ChangeRecord]) -> String {
    match changes {
        [c] => match c.action {
            ChangeAction::Disable => format!("关闭「{}」", c.name),
            ChangeAction::Enable => format!("开启「{}」", c.name),
            ChangeAction::ClassicOn => "Win11 默认显示经典菜单".into(),
            ChangeAction::ClassicOff => "恢复 Win11 新菜单".into(),
            ChangeAction::Created => format!("添加「{}」", c.name),
            ChangeAction::Removed => format!("删除「{}」", c.name),
            _ => c.name.clone(),
        },
        _ if changes.iter().all(|c| c.action == ChangeAction::Disable) => format!("关闭 {} 个菜单项", changes.len()),
        _ if changes.iter().all(|c| c.action == ChangeAction::Enable) => format!("开启 {} 个菜单项", changes.len()),
        _ => format!("调整 {} 项", changes.len()),
    }
}

fn opposite(a: ChangeAction) -> ChangeAction {
    match a {
        ChangeAction::Disable => ChangeAction::Enable,
        ChangeAction::Enable => ChangeAction::Disable,
        ChangeAction::ClassicOn => ChangeAction::ClassicOff,
        ChangeAction::ClassicOff => ChangeAction::ClassicOn,
        ChangeAction::Added => ChangeAction::Disable,
        ChangeAction::Baseline => ChangeAction::Baseline,
        ChangeAction::Recovered => ChangeAction::Recovered,
        ChangeAction::Created => ChangeAction::Removed,
        ChangeAction::Removed => ChangeAction::Created,
    }
}

fn classic_record(on: bool, ops: Vec<Op>) -> ChangeRecord {
    ChangeRecord {
        id: new_id("c"),
        action: if on { ChangeAction::ClassicOn } else { ChangeAction::ClassicOff },
        item_id: None,
        name: "默认右键菜单样式".into(),
        detail: if on { "Win11 新菜单 → 经典菜单".into() } else { "经典菜单 → Win11 新菜单".into() },
        undone: false,
        ops,
        restart: true,
        reverts: None,
    }
}

/// 撤销前核对注册表：把要执行的操作在“影子”里按顺序走一遍。
/// 每一步开始前，值应该是它的 before（还没被动过）或 after（别处已经改成了目标值，无妨）；
/// 两样都不是，就是在 Tidyclick 之外被改成了别的样子，直接撤销会把那次修改盖掉。
#[derive(Default)]
struct Shadow {
    values: HashMap<(Hive, String, String), Option<Data>>,
}

impl Shadow {
    fn drifted(&mut self, reg: &dyn Registry, ops: &[Op]) -> Result<bool> {
        let mut drifted = false;
        for op in ops {
            // 键只有“在 / 不在”两种状态，总等于 before 或 after，只需要看值
            if let Op::Value { hive, path, name, before, after } = op {
                let key = (*hive, path.to_lowercase(), name.to_lowercase());
                let cur = match self.values.get(&key) {
                    Some(v) => v.clone(),
                    None => reg.get(*hive, path, name)?,
                };
                if cur != *before && cur != *after {
                    drifted = true;
                }
                self.values.insert(key, after.clone());
            }
        }
        Ok(drifted)
    }
}

fn conflict(names: &[String]) -> Error {
    let mut who: String = names.iter().take(3).map(|n| format!("「{n}」")).collect();
    if names.len() > 3 {
        who.push_str(&format!("等 {} 项", names.len()));
    }
    Error::Conflict(format!("{who}在 Tidyclick 之外又被改过，可能是别的软件或手动改的。继续撤销会覆盖那次修改。"))
}

/// 这一步是不是已经写进注册表了
fn is_applied(reg: &dyn Registry, op: &Op) -> bool {
    match op {
        Op::Value { hive, path, name, before, after } => {
            let cur = reg.get(*hive, path, name).ok().flatten();
            cur == *after && cur != *before
        }
        Op::Key { hive, path, after, .. } => reg.key_exists(*hive, path).is_ok_and(|e| e == *after),
        Op::Hidden { path, before, after } => before != after && reg.file_hidden(path).ok().flatten() == Some(*after),
    }
}

/// 读上次存下的扫描结果。读不出来就当没有
pub fn read_scan_cache(path: &Path) -> Option<ScanResult> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// 只看不动：扫描一遍，再让 Windows 生成经典菜单。不读也不写历史和上次的扫描结果
pub fn look(reg: Box<dyn Registry + Send>, platform: Box<dyn Platform>) -> Result<ScanResult> {
    let mut engine = Engine::new(reg, platform, HistoryStore::in_memory());
    let scan = engine.scan()?;
    let Some(job) = engine.classic_job() else { return Ok(scan) };
    let done = job.run();
    engine.finish_classic(&done);
    if let Some(done) = job.retry(done) {
        engine.finish_classic(&done);
    }
    Ok(engine.last.unwrap_or(scan))
}

impl Engine {
    pub fn new(reg: Box<dyn Registry + Send>, platform: Box<dyn Platform>, store: HistoryStore) -> Self {
        let cache = store.path().map(|p| p.with_file_name(SCAN_CACHE));
        Self { reg, platform, store, last: None, restart_pending: false, cache }
    }

    /// 存下这次的扫描结果，失败了也不影响使用
    fn save_scan_cache(&self, scan: &ScanResult) {
        let Some(path) = &self.cache else { return };
        let mut scan = scan.clone();
        scan.notice = None;
        let Ok(bytes) = serde_json::to_vec(&scan) else { return };
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }

    fn state(&self) -> Result<State> {
        let scan = self.last.clone().ok_or_else(|| Error::NotFound("还没有扫描".into()))?;
        Ok(State { scan, history: self.store.views(), restart_pending: self.restart_pending })
    }

    pub fn history(&self) -> Vec<SnapshotView> {
        self.store.views()
    }

    /// 和第一次扫描时相比，现在有几项开关不一样。卸载前问用户要不要恢复时用
    pub fn changed_since_baseline(&mut self) -> Result<usize> {
        let scan = self.current()?;
        let Some(base) = self.store.data.baseline.as_ref() else { return Ok(0) };
        let mut n = scan.items.iter().filter(|i| base.states.get(&i.id).is_some_and(|&want| want != i.enabled)).count();
        if scan.os.win11 && scan.classic_menu != base.classic {
            n += 1;
        }
        Ok(n)
    }

    pub fn restart_pending(&self) -> bool {
        self.restart_pending
    }

    fn current(&mut self) -> Result<ScanResult> {
        match &self.last {
            Some(s) => Ok(s.clone()),
            None => self.scan(),
        }
    }

    /// 写注册表：先把要写的内容记进 journal 并存盘，再写。
    /// 写失败时 apply_ops 已经全部退回，journal 也一起清掉。
    fn write(&mut self, title: &str, ops: &[Op]) -> Result<()> {
        self.store.data.journal = Some(Journal { time: now_ms(), title: title.to_string(), ops: ops.to_vec() });
        if let Err(e) = self.store.save() {
            self.store.data.journal = None;
            return Err(e);
        }
        if let Err(e) = apply_ops(&*self.reg, ops) {
            self.store.data.journal = None;
            let _ = self.store.save();
            return Err(e);
        }
        Ok(())
    }

    /// 写完了：新的历史和清空的 journal 一起存盘
    fn commit(&mut self) -> Result<()> {
        self.store.data.journal = None;
        self.store.save()
    }

    /// 上次写注册表写到一半就退出了：把已经写进去的退回去；
    /// 退不回去的（比如要管理员权限）记成一张快照，用户可以在快照里撤销。
    fn recover(&mut self) -> Option<String> {
        let j = self.store.data.journal.take()?;
        let mut applied = 0usize;
        let mut stuck: Vec<Op> = Vec::new();
        for op in j.ops.iter().rev() {
            if !is_applied(&*self.reg, op) {
                continue;
            }
            applied += 1;
            if apply_ops(&*self.reg, std::slice::from_ref(&op.inverse())).is_err() {
                stuck.push(op.clone());
            }
        }
        let notice = if applied == 0 {
            format!("上次的「{}」没有完成，注册表没有被改动。", j.title)
        } else if stuck.is_empty() {
            format!("上次的「{}」没有完成，已经自动退回到改动之前。", j.title)
        } else {
            let n = stuck.len();
            stuck.reverse();
            self.store.data.snapshots.insert(
                0,
                Snapshot {
                    id: new_id("s"),
                    // 用现在的时间：快照按时间清理，journal 里的时间可能很久以前
                    time: now_ms(),
                    title: format!("未完成：{}", j.title),
                    kind: SnapshotKind::Manual,
                    changes: vec![ChangeRecord {
                        id: new_id("c"),
                        action: ChangeAction::Recovered,
                        item_id: None,
                        name: j.title.clone(),
                        detail: format!("上次写到一半退出，有 {n} 处没能自动退回，撤销这一条即可恢复"),
                        undone: false,
                        ops: stuck,
                        restart: true,
                        reverts: None,
                    }],
                },
            );
            format!("上次的「{}」没有完成，有 {n} 处没能自动退回，已经记在快照里，可以在那里撤销。", j.title)
        };
        let _ = self.store.save();
        Some(notice)
    }

    /// 扫描一遍。第一次扫描时记下基线；之后发现新冒出来的菜单项就记一张“检测到新菜单项”。
    pub fn scan(&mut self) -> Result<ScanResult> {
        let notice = self.recover();
        let mut scan = self.platform.scan(&*self.reg)?;
        scan.notice = notice;
        // Windows 生成的经典菜单随后才来（classic_job），先沿用上次的
        match &self.last {
            Some(prev) => classic::carry_over(prev, &mut scan),
            None => {
                if let Some(prev) = self.cache.as_deref().and_then(read_scan_cache) {
                    classic::carry_over(&prev, &mut scan);
                }
            }
        }
        let now = now_ms();
        let data = &mut self.store.data;
        if data.baseline.is_none() {
            data.baseline = Some(Baseline {
                time: now,
                states: scan.items.iter().map(|i| (i.id.clone(), i.enabled)).collect(),
                classic: scan.classic_menu,
            });
            data.snapshots.insert(
                0,
                Snapshot {
                    id: new_id("s"),
                    time: now,
                    title: "首次扫描".into(),
                    kind: SnapshotKind::Baseline,
                    changes: vec![ChangeRecord {
                        id: new_id("c"),
                        action: ChangeAction::Baseline,
                        item_id: None,
                        name: format!("记录了 {} 个菜单项", scan.items.len()),
                        detail: "作为最初状态保存，可随时回到这里".into(),
                        undone: false,
                        ops: vec![],
                        restart: false,
                        reverts: None,
                    }],
                },
            );
        } else if data.coverage < COVERAGE {
            // 新版本能扫到更多种类的菜单项（新建、发送到、按文件类型的菜单）。
            // 这次多出来的不是软件新加的，不记成“检测到新菜单项”，把它们现在的状态补进基线
            if let Some(base) = data.baseline.as_mut() {
                for i in &scan.items {
                    base.states.entry(i.id.clone()).or_insert(i.enabled);
                }
            }
        } else {
            let added: Vec<ChangeRecord> = scan
                .items
                .iter()
                .filter(|i| !data.known.contains(&i.id) && i.enabled)
                .map(|i| ChangeRecord {
                    id: new_id("c"),
                    action: ChangeAction::Added,
                    item_id: Some(i.id.clone()),
                    name: i.name.clone(),
                    detail: format!("{} 添加 · {}", i.source.name, i.describe().split_once(" · ").map(|x| x.1).unwrap_or("")),
                    undone: false,
                    ops: vec![],
                    restart: i.needs_restart,
                    reverts: None,
                })
                .collect();
            if !added.is_empty() {
                data.snapshots.insert(0, Snapshot { id: new_id("s"), time: now, title: "检测到新菜单项".into(), kind: SnapshotKind::Detected, changes: added });
            }
        }
        data.coverage = COVERAGE;
        data.known.extend(scan.items.iter().map(|i| i.id.clone()));
        self.store.prune(now);
        self.store.save()?;
        self.save_scan_cache(&scan);
        self.last = Some(scan.clone());
        Ok(scan)
    }

    /// 最近一次扫描的时间。用来看一次操作有没有重新扫描
    pub fn last_scanned_at(&self) -> Option<u64> {
        self.last.as_ref().map(|s| s.scanned_at)
    }

    /// 为最近一次扫描生成经典菜单要的东西。生成要一两秒，拿出来在引擎外面跑（ClassicJob::run），别占着引擎
    pub fn classic_job(&self) -> Option<ClassicJob> {
        let prober = self.platform.menu_prober()?;
        let scan = self.last.as_ref()?;
        Some(ClassicJob { scanned_at: scan.scanned_at, items: scan.items.clone(), prober })
    }

    /// 生成好了：记进那次扫描。这期间又扫描过了就不要了（新扫描会再生成一次）
    pub fn finish_classic(&mut self, done: &ClassicDone) -> Option<ClassicUpdate> {
        let scan = self.last.as_mut().filter(|s| s.scanned_at == done.scanned_at)?;
        classic::apply_scan(done.answers.clone(), scan);
        let update = classic::update_of(scan);
        let copy = scan.clone();
        self.save_scan_cache(&copy);
        Some(update)
    }

    fn precheck(&self, ops: &[Op]) -> Result<()> {
        if !self.platform.elevated() && ops.iter().any(Op::needs_admin) {
            return Err(Error::NeedsElevation);
        }
        Ok(())
    }

    /// 改完以后：通知资源管理器，需要并且允许的话重启它，再重新扫描
    fn finish(&mut self, restart_needed: bool, restart: bool) -> Result<bool> {
        self.platform.notify_changed();
        self.restart_pending |= restart_needed;
        let restarted = restart && self.restart_pending && self.platform.restart_explorer().is_ok();
        if restarted {
            self.restart_pending = false;
        }
        self.scan()?;
        Ok(restarted)
    }

    pub fn apply(&mut self, req: &ApplyRequest) -> Result<ApplyOutcome> {
        let scan = self.current()?;
        let mut changes = Vec::new();
        for p in &req.changes {
            let item = scan.find(&p.item_id).ok_or_else(|| Error::NotFound("有一项已经不在了，请重新扫描".into()))?;
            if item.enabled == p.enabled {
                continue;
            }
            let ops = toggle_ops(&*self.reg, item, p.enabled)?;
            changes.push(ChangeRecord {
                id: new_id("c"),
                action: if p.enabled { ChangeAction::Enable } else { ChangeAction::Disable },
                item_id: Some(item.id.clone()),
                name: item.name.clone(),
                detail: item.describe(),
                undone: false,
                ops,
                restart: item.needs_restart,
                reverts: None,
            });
        }
        if let Some(on) = req.classic_menu {
            if on != scan.classic_menu {
                changes.push(classic_record(on, classic_ops(&*self.reg, on)?));
            }
        }
        if changes.is_empty() {
            return Ok(ApplyOutcome { state: self.state()?, snapshot_id: String::new(), restarted: false });
        }

        let all: Vec<Op> = changes.iter().flat_map(|c| c.ops.clone()).collect();
        self.precheck(&all)?;
        let title = title_for(&changes);
        self.write(&title, &all)?;

        let restart_needed = changes.iter().any(|c| c.restart);
        let snap = Snapshot { id: new_id("s"), time: now_ms(), title, kind: SnapshotKind::Manual, changes };
        let snapshot_id = snap.id.clone();
        self.store.data.snapshots.insert(0, snap);
        self.commit()?;
        let restarted = self.finish(restart_needed, req.restart_explorer)?;
        Ok(ApplyOutcome { state: self.state()?, snapshot_id, restarted })
    }

    /// 把一组改动写进注册表并记成一张手动快照
    fn record(&mut self, changes: Vec<ChangeRecord>, restart: bool) -> Result<ApplyOutcome> {
        let all: Vec<Op> = changes.iter().flat_map(|c| c.ops.clone()).collect();
        self.precheck(&all)?;
        let title = title_for(&changes);
        self.write(&title, &all)?;
        let restart_needed = changes.iter().any(|c| c.restart);
        let snap = Snapshot { id: new_id("s"), time: now_ms(), title, kind: SnapshotKind::Manual, changes };
        let snapshot_id = snap.id.clone();
        self.store.data.snapshots.insert(0, snap);
        self.commit()?;
        let restarted = self.finish(restart_needed, restart)?;
        Ok(ApplyOutcome { state: self.state()?, snapshot_id, restarted })
    }

    /// 添加一条自己的菜单项（见 custom.rs）。写在当前用户下，不需要管理员权限，也不用重启资源管理器
    pub fn add_custom(&mut self, spec: &CustomSpec) -> Result<ApplyOutcome> {
        let spec = custom::normalize(spec)?;
        let key = custom::key_name(now_ms());
        let ops = custom::create_ops(&*self.reg, &spec, &key)?;
        let program = spec.program.rsplit(['\\', '/']).next().unwrap_or(&spec.program).to_string();
        let scenes: Vec<&str> = spec.scenes.iter().map(|s| s.label()).collect();
        let change = ChangeRecord {
            id: new_id("c"),
            action: ChangeAction::Created,
            item_id: None,
            name: spec.name.clone(),
            detail: format!("{program} · {} · 经典菜单", scenes.join("、")),
            undone: false,
            ops,
            restart: false,
            reverts: None,
        };
        self.record(vec![change], false)
    }

    /// 删除一条在 Tidyclick 里添加的菜单项。记成快照，可以撤销
    pub fn remove_custom(&mut self, item_id: &str) -> Result<ApplyOutcome> {
        let scan = self.current()?;
        let item = scan.find(item_id).ok_or_else(|| Error::NotFound("这个菜单项已经不在了，请重新扫描".into()))?;
        let Target::Verbs(keys) = &item.target else {
            return Err(Error::Unsupported("只能删除在 Tidyclick 里添加的菜单项".into()));
        };
        if !item.custom {
            return Err(Error::Unsupported("只能删除在 Tidyclick 里添加的菜单项".into()));
        }
        let change = ChangeRecord {
            id: new_id("c"),
            action: ChangeAction::Removed,
            item_id: Some(item.id.clone()),
            name: item.name.clone(),
            detail: item.describe(),
            undone: false,
            ops: custom::remove_ops(&*self.reg, keys)?,
            restart: false,
            reverts: None,
        };
        self.record(vec![change], false)
    }

    /// 单条撤销 / 重做。force 为 false 时，发现那一项在别处又被改过就停下来，返回 Conflict。
    pub fn undo_change(&mut self, snap_id: &str, change_id: &str, restart: bool, force: bool) -> Result<State> {
        let c = self
            .store
            .data
            .snapshots
            .iter()
            .find(|s| s.id == snap_id)
            .and_then(|s| s.changes.iter().find(|c| c.id == change_id))
            .cloned()
            .ok_or_else(|| Error::NotFound("找不到这条改动".into()))?;

        let (ops_to_run, new_ops) = match (c.action, c.undone) {
            (ChangeAction::Baseline, _) => return self.state(),
            // 软件新加的项：“关闭它”时才按当前状态生成要写的值
            (ChangeAction::Added, false) => {
                let scan = self.current()?;
                let item = scan.find(c.item_id.as_deref().unwrap_or_default()).ok_or_else(|| Error::NotFound("这个菜单项已经不在了".into()))?;
                let ops = toggle_ops(&*self.reg, item, false)?;
                (ops.clone(), Some(ops))
            }
            (ChangeAction::Added, true) => (inverse_all(&c.ops), Some(vec![])),
            (_, false) => (inverse_all(&c.ops), None),
            (_, true) => (c.ops.clone(), None),
        };
        self.precheck(&ops_to_run)?;
        // 照着记录退回的，先核对注册表在别处有没有被改过；刚按当前状态生成的不用核对
        let fresh = c.action == ChangeAction::Added && !c.undone;
        if !fresh && !force && Shadow::default().drifted(&*self.reg, &ops_to_run)? {
            return Err(conflict(std::slice::from_ref(&c.name)));
        }
        let title = if c.undone { format!("重做「{}」", c.name) } else { format!("撤销「{}」", c.name) };
        self.write(&title, &ops_to_run)?;

        let undone = !c.undone;
        if let Some(rec) = self.store.change_mut(snap_id, change_id) {
            rec.undone = undone;
            if let Some(ops) = new_ops {
                rec.ops = ops;
            }
        }
        // 还原快照里的一条被撤销，它当初撤销的那条就重新生效，反之亦然
        if let Some((s, o)) = &c.reverts {
            let ops = c.ops.clone();
            if let Some(orig) = self.store.change_mut(s, o) {
                orig.undone = !undone;
                if orig.action == ChangeAction::Added {
                    orig.ops = if undone { vec![] } else { ops };
                }
            }
        }
        self.commit()?;
        self.finish(c.restart, restart)?;
        self.state()
    }

    /// 还原到某张快照之前：撤销这张及之后所有还有效的改动，存成一张新的“还原”快照
    pub fn restore_before(&mut self, snap_id: &str, restart: bool, force: bool) -> Result<RestoreOutcome> {
        let idx = self.store.find(snap_id).ok_or_else(|| Error::NotFound("找不到这张快照".into()))?;
        let target = self.store.data.snapshots[idx].clone();
        let scan = self.current()?;
        let mut records: Vec<ChangeRecord> = Vec::new();
        let mut drifted: Vec<String> = Vec::new();

        if target.kind == SnapshotKind::Baseline {
            // 回到基线是按当前状态重新生成要写的值，不需要核对
            let base = self.store.data.baseline.clone().unwrap_or_default();
            for item in &scan.items {
                let Some(&want) = base.states.get(&item.id) else { continue };
                if item.enabled != want {
                    records.push(ChangeRecord {
                        id: new_id("r"),
                        action: if want { ChangeAction::Enable } else { ChangeAction::Disable },
                        item_id: Some(item.id.clone()),
                        name: item.name.clone(),
                        detail: item.describe(),
                        undone: false,
                        ops: toggle_ops(&*self.reg, item, want)?,
                        restart: item.needs_restart,
                        reverts: None,
                    });
                }
            }
            if scan.os.win11 && scan.classic_menu != base.classic {
                records.push(classic_record(base.classic, classic_ops(&*self.reg, base.classic)?));
            }
        } else {
            let mut shadow = Shadow::default();
            for s in &self.store.data.snapshots[..=idx] {
                for c in s.changes.iter().rev() {
                    if c.undone || c.action == ChangeAction::Baseline {
                        continue;
                    }
                    let ops = if c.action == ChangeAction::Added {
                        let ops = match c.item_id.as_deref().and_then(|id| scan.find(id)) {
                            Some(item) if item.enabled => toggle_ops(&*self.reg, item, false)?,
                            _ => continue,
                        };
                        shadow.drifted(&*self.reg, &ops)?;
                        ops
                    } else {
                        let ops = inverse_all(&c.ops);
                        if shadow.drifted(&*self.reg, &ops)? {
                            drifted.push(c.name.clone());
                        }
                        ops
                    };
                    records.push(ChangeRecord {
                        id: new_id("r"),
                        action: opposite(c.action),
                        item_id: c.item_id.clone(),
                        name: c.name.clone(),
                        detail: c.detail.clone(),
                        undone: false,
                        ops,
                        restart: c.restart,
                        reverts: Some((s.id.clone(), c.id.clone())),
                    });
                }
            }
        }

        if records.is_empty() {
            return Ok(RestoreOutcome { state: self.state()?, snapshot_id: String::new(), count: 0 });
        }
        let all: Vec<Op> = records.iter().flat_map(|r| r.ops.clone()).collect();
        self.precheck(&all)?;
        if !force && !drifted.is_empty() {
            return Err(conflict(&drifted));
        }
        let title = if target.kind == SnapshotKind::Baseline { "回到首次扫描时的状态".to_string() } else { format!("还原到「{}」之前", target.title) };
        self.write(&title, &all)?;

        for r in &records {
            if let Some((s, o)) = &r.reverts {
                let ops = r.ops.clone();
                if let Some(orig) = self.store.change_mut(s, o) {
                    orig.undone = true;
                    if orig.action == ChangeAction::Added {
                        orig.ops = ops;
                    }
                }
            }
        }
        let count = records.len();
        let restart_needed = records.iter().any(|r| r.restart);
        let snap = Snapshot { id: new_id("s"), time: now_ms(), title, kind: SnapshotKind::Restore, changes: records };
        let snapshot_id = snap.id.clone();
        self.store.data.snapshots.insert(0, snap);
        self.commit()?;
        self.finish(restart_needed, restart)?;
        Ok(RestoreOutcome { state: self.state()?, snapshot_id, count })
    }

    /// 撤销一次整体还原：把还原快照里每一条退回去，并删掉这张快照
    pub fn undo_restore(&mut self, snap_id: &str, restart: bool, force: bool) -> Result<State> {
        let idx = self.store.find(snap_id).ok_or_else(|| Error::NotFound("找不到这张快照".into()))?;
        let snap = self.store.data.snapshots[idx].clone();
        if snap.kind != SnapshotKind::Restore {
            return Err(Error::Unsupported("这张快照不是一次还原".into()));
        }
        let live: Vec<&ChangeRecord> = snap.changes.iter().filter(|c| !c.undone).collect();
        let ops: Vec<Op> = live.iter().rev().flat_map(|c| inverse_all(&c.ops)).collect();
        self.precheck(&ops)?;
        if !force {
            let mut shadow = Shadow::default();
            let mut drifted = Vec::new();
            for c in live.iter().rev() {
                if shadow.drifted(&*self.reg, &inverse_all(&c.ops))? {
                    drifted.push(c.name.clone());
                }
            }
            if !drifted.is_empty() {
                return Err(conflict(&drifted));
            }
        }
        self.write(&format!("撤销「{}」", snap.title), &ops)?;
        for c in &live {
            if let Some((s, o)) = &c.reverts {
                if let Some(orig) = self.store.change_mut(s, o) {
                    orig.undone = false;
                    if orig.action == ChangeAction::Added {
                        orig.ops.clear();
                    }
                }
            }
        }
        self.store.data.snapshots.remove(idx);
        self.commit()?;
        self.finish(live.iter().any(|c| c.restart), restart)?;
        self.state()
    }

    pub fn restart_explorer(&mut self) -> Result<()> {
        self.platform.restart_explorer()?;
        self.restart_pending = false;
        Ok(())
    }

    pub fn find_item(&self, id: &str) -> Option<&MenuItem> {
        self.last.as_ref()?.find(id)
    }

    /// 测试里用来模拟“别的软件改了注册表”
    #[cfg(test)]
    pub(crate) fn reg(&self) -> &dyn Registry {
        &*self.reg
    }
}

/// 一项是不是在注册表里被关掉了
pub fn is_disabled(reg: &dyn Registry, kind: ItemKind, target: &Target) -> bool {
    match (kind, target) {
        // 系统级的命令也可能是在当前用户下隐藏的（见 verb_ops）
        (_, Target::Verbs(keys)) => keys.iter().any(|k| [k.hive, Hive::Hkcu].iter().any(|h| reg.get(*h, &k.path, LEGACY_DISABLE).ok().flatten().is_some())),
        (_, Target::Clsid(c)) => blocked(reg, c),
        (_, Target::Handler { clsid, active, .. }) => !active || blocked(reg, clsid),
        (_, Target::ShellNew(parents)) => !parents.iter().any(|p| reg.key_exists(p.hive, &format!(r"{}\{SHELL_NEW}", p.path)).unwrap_or(false)),
        (_, Target::File(path)) => reg.file_hidden(path).ok().flatten().unwrap_or(false),
        _ => false,
    }
}

/// 在 Blocked 里（不管是谁加的）
fn blocked(reg: &dyn Registry, clsid: &str) -> bool {
    [Hive::Hkcu, Hive::Hklm].iter().any(|h| reg.get(*h, BLOCKED, clsid).ok().flatten().is_some())
}
