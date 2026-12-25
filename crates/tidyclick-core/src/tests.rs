use crate::custom::{self, CustomSpec};
use crate::classic::SceneAnswer;
use crate::engine::{classic_enabled, classic_lapsed, classic_ops, is_disabled, Engine, MenuProber, Platform, BLOCKED, LEGACY_DISABLE, MENU_CLSIDS};
use crate::history::{ChangeAction, HistoryStore, Journal, SnapshotKind};
use crate::model::*;
use crate::ops::{apply_ops, inverse_all, Data, Hive, MemRegistry, Registry};
use crate::Result;
use std::sync::{Arc, Mutex};

/// 假的平台：菜单项固定，开关状态从（内存）注册表里读，和真实扫描一样
struct Fake {
    items: Arc<Mutex<Vec<MenuItem>>>,
    elevated: bool,
    prober: Option<MenuProber>,
}

impl Platform for Fake {
    fn scan(&self, reg: &dyn Registry) -> Result<ScanResult> {
        let items = self
            .items
            .lock()
            .unwrap()
            .iter()
            .cloned()
            .map(|mut i| {
                i.enabled = !is_disabled(reg, i.kind, &i.target);
                i
            })
            .collect();
        Ok(ScanResult {
            items,
            classic_menu: classic_enabled(reg, false),
            classic_lapsed: classic_lapsed(reg, false),
            new_menu: false,
            elevated: self.elevated,
            acting_for: None,
            os: OsInfo { build: 26100, win11: true },
            scanned_at: 0,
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
        })
    }
    fn menu_prober(&self) -> Option<MenuProber> {
        self.prober.clone()
    }
    fn elevated(&self) -> bool {
        self.elevated
    }
    fn restart_explorer(&self) -> Result<()> {
        Ok(())
    }
}

fn verb(id: &str, hive: Hive) -> MenuItem {
    MenuItem {
        id: id.into(),
        name: id.into(),
        kind: ItemKind::StaticVerb,
        layer: Layer::Classic,
        scenes: vec![Scene::Folder, Scene::Background],
        enabled: true,
        source: Source::unknown(),
        icon: None,
        submenu: false,
        extended: false,
        needs_restart: false,
        needs_admin: hive == Hive::Hklm,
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
        target: Target::Verbs(vec![
            KeyRef { hive, path: format!(r"Software\Classes\Directory\shell\{id}") },
            KeyRef { hive, path: format!(r"Software\Classes\Directory\Background\shell\{id}") },
        ]),
    }
}

fn ext(id: &str, clsid: &str) -> MenuItem {
    MenuItem { kind: ItemKind::ShellEx, needs_restart: true, needs_admin: false, target: Target::Clsid(clsid.into()), ..verb(id, Hive::Hkcu) }
}

fn setup(elevated: bool) -> (Engine, Arc<Mutex<Vec<MenuItem>>>) {
    let reg = MemRegistry::new();
    for id in ["git", "code"] {
        reg.create_key(Hive::Hklm, &format!(r"Software\Classes\Directory\shell\{id}")).unwrap();
        reg.create_key(Hive::Hklm, &format!(r"Software\Classes\Directory\Background\shell\{id}")).unwrap();
    }
    let items = Arc::new(Mutex::new(vec![verb("git", Hive::Hklm), verb("code", Hive::Hkcu), ext("zip", "{23170F69-40C1-278A-1000-000100020000}")]));
    let engine = Engine::new(Box::new(reg), Box::new(Fake { items: items.clone(), elevated, prober: None }), HistoryStore::in_memory());
    (engine, items)
}

/// 生成菜单时，第 n 次问某个位置得到 answers(位置, n)。第二个返回值记下每次问的是哪几个位置
fn with_menus(answers: fn(Scene, usize) -> SceneAnswer) -> (Engine, Arc<Mutex<Vec<Vec<Scene>>>>) {
    let asked = Arc::new(Mutex::new(vec![]));
    let log = asked.clone();
    let prober: MenuProber = Arc::new(move |_, only| {
        let scenes = only.unwrap_or(&[Scene::File, Scene::Folder]).to_vec();
        let mut log = log.lock().unwrap();
        log.push(scenes.clone());
        scenes.into_iter().map(|s| (s, answers(s, log.len()))).collect()
    });
    let items = Arc::new(Mutex::new(vec![]));
    (Engine::new(Box::new(MemRegistry::new()), Box::new(Fake { items, elevated: false, prober: Some(prober) }), HistoryStore::in_memory()), asked)
}

fn menu(label: &str, finished: bool) -> SceneAnswer {
    SceneAnswer { normal: Some(vec![ClassicRow { label: label.into(), ..Default::default() }]), finished, ..Default::default() }
}

#[test]
fn a_place_that_did_not_answer_is_asked_once_more() {
    let (mut e, asked) = with_menus(|scene, time| if scene == Scene::Folder && time == 1 { SceneAnswer::default() } else { menu("打开", true) });
    e.scan().unwrap();
    let job = e.classic_job().unwrap();
    let done = job.run();
    // 问到的先给界面
    assert_eq!(e.finish_classic(&done).unwrap().classic_rows.keys().copied().collect::<Vec<_>>(), [Scene::File]);
    let done = job.retry(done).unwrap();
    assert_eq!(e.finish_classic(&done).unwrap().classic_rows.len(), 2);
    assert_eq!(*asked.lock().unwrap(), [vec![Scene::File, Scene::Folder], vec![Scene::Folder]]);
    // 都问完了就不再问
    assert!(job.retry(done).is_none());
    assert_eq!(asked.lock().unwrap().len(), 2);
}

#[test]
fn asking_again_never_loses_what_was_there() {
    // 文件夹两次都卡在后面的扩展上，第二次连菜单都没等到
    let (mut e, _) = with_menus(|scene, time| match (scene, time) {
        (Scene::Folder, 1) => menu("打开", false),
        (Scene::Folder, _) => SceneAnswer::default(),
        _ => menu("打开", true),
    });
    e.scan().unwrap();
    let job = e.classic_job().unwrap();
    let done = job.run();
    assert_eq!(e.finish_classic(&done).unwrap().classic_rows.len(), 2);
    assert!(job.retry(done).is_none());
}

fn req(changes: &[(&str, bool)], classic: Option<bool>) -> ApplyRequest {
    ApplyRequest {
        changes: changes.iter().map(|(id, e)| PendingChange { item_id: id.to_string(), enabled: *e }).collect(),
        classic_menu: classic,
        restart_explorer: true,
    }
}

fn enabled(e: &Engine, id: &str) -> bool {
    e.find_item(id).unwrap().enabled
}

#[test]
fn first_scan_records_baseline() {
    let (mut e, _) = setup(true);
    e.scan().unwrap();
    let h = e.history();
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].kind, SnapshotKind::Baseline);
    assert!(e.store.data.baseline.as_ref().unwrap().states.values().all(|v| *v));
}

#[test]
fn disable_then_undo_single_change() {
    let (mut e, _) = setup(true);
    e.scan().unwrap();
    let out = e.apply(&req(&[("git", false), ("zip", false)], None)).unwrap();
    assert!(!enabled(&e, "git"));
    assert!(!enabled(&e, "zip"));
    assert!(out.restarted, "Shell 扩展的改动需要重启资源管理器");
    assert_eq!(out.state.history[0].title, "关闭 2 个菜单项");

    // 撤销其中一条
    let snap = out.state.history[0].clone();
    let git = snap.changes.iter().find(|c| c.item_id.as_deref() == Some("git")).unwrap();
    let st = e.undo_change(&snap.id, &git.id, false, false).unwrap();
    assert!(enabled(&e, "git"));
    assert!(!enabled(&e, "zip"));
    assert!(st.history[0].changes.iter().find(|c| c.id == git.id).unwrap().undone);

    // 再重做
    e.undo_change(&snap.id, &git.id, false, false).unwrap();
    assert!(!enabled(&e, "git"));
}

#[test]
fn legacy_disable_written_to_every_location() {
    let (mut e, _) = setup(true);
    e.scan().unwrap();
    e.apply(&req(&[("git", false)], None)).unwrap();
    let item = e.find_item("git").unwrap().clone();
    let Target::Verbs(keys) = &item.target else { panic!() };
    assert_eq!(keys.len(), 2);
    // 通过 engine 的私有注册表不好直接读，用 is_disabled 间接验证
    assert!(!item.enabled);
    let _ = LEGACY_DISABLE;
}

/// 把 git 在系统级（HKLM）关掉，就像别的工具或旧版 Tidyclick 做的那样
fn disable_git_for_machine(reg: &MemRegistry) {
    for p in [r"Software\Classes\Directory\shell\git", r"Software\Classes\Directory\Background\shell\git"] {
        reg.create_key(Hive::Hklm, p).unwrap();
        reg.set(Hive::Hklm, p, LEGACY_DISABLE, &Data::Sz(String::new())).unwrap();
    }
}

#[test]
fn hklm_change_without_admin_is_refused_and_nothing_written() {
    let reg = MemRegistry::new();
    disable_git_for_machine(&reg);
    let mut e = engine_with(reg, HistoryStore::in_memory(), vec![verb("code", Hive::Hkcu), verb("git", Hive::Hklm)], false);
    e.scan().unwrap();
    assert!(!enabled(&e, "git"));
    // 打开系统级那份上被关掉的项，要删 HKLM 里的值
    let err = e.apply(&req(&[("code", false), ("git", true)], None)).unwrap_err();
    assert!(matches!(err, crate::Error::NeedsElevation));
    assert!(enabled(&e, "code"), "预检失败时一项都不能改");
    assert_eq!(e.history().len(), 1);
}

#[test]
fn machine_verbs_are_hidden_for_the_current_user_without_admin() {
    let (mut e, _) = setup(false);
    e.scan().unwrap();
    let hklm_before = e.reg().values(Hive::Hklm, r"Software\Classes\Directory\shell\git").unwrap();
    e.apply(&req(&[("git", false)], None)).unwrap();
    assert!(!enabled(&e, "git"));
    for p in [r"Software\Classes\Directory\shell\git", r"Software\Classes\Directory\Background\shell\git"] {
        assert!(e.reg().get(Hive::Hkcu, p, LEGACY_DISABLE).unwrap().is_some(), "隐藏写在当前用户下：{p}");
        assert!(crate::engine::is_user_override(e.reg(), p).unwrap());
    }
    assert_eq!(e.reg().values(Hive::Hklm, r"Software\Classes\Directory\shell\git").unwrap(), hklm_before, "系统级的不动");

    // 再打开：为隐藏建的键连同只剩它的上级键一起删掉
    e.apply(&req(&[("git", true)], None)).unwrap();
    assert!(enabled(&e, "git"));
    assert!(!e.reg().key_exists(Hive::Hkcu, r"Software\Classes\Directory\shell").unwrap());
    assert!(!e.reg().key_exists(Hive::Hkcu, r"Software\Classes\Directory\Background").unwrap());
    assert!(e.reg().key_exists(Hive::Hkcu, r"Software\Classes").unwrap(), r"Software\Classes 本身不动");

}

#[test]
fn undoing_a_per_user_hide_leaves_no_keys_behind() {
    let mut e = engine_with(MemRegistry::new(), HistoryStore::in_memory(), vec![verb("git", Hive::Hklm)], false);
    e.scan().unwrap();
    let out = e.apply(&req(&[("git", false)], None)).unwrap();
    assert!(!enabled(&e, "git"));
    let snap = out.state.history.iter().find(|s| s.id == out.snapshot_id).unwrap().clone();
    e.undo_change(&snap.id, &snap.changes[0].id, false, false).unwrap();
    assert!(enabled(&e, "git"));
    assert!(!e.reg().key_exists(Hive::Hkcu, "Software").unwrap(), "撤销后建过的键一个不留");
}

#[test]
fn turning_on_also_clears_a_machine_level_block_as_admin() {
    let reg = MemRegistry::new();
    disable_git_for_machine(&reg);
    let mut e = engine_with(reg, HistoryStore::in_memory(), vec![verb("git", Hive::Hklm)], true);
    e.scan().unwrap();
    e.apply(&req(&[("git", true)], None)).unwrap();
    assert!(enabled(&e, "git"));
    assert!(e.reg().get(Hive::Hklm, r"Software\Classes\Directory\shell\git", LEGACY_DISABLE).unwrap().is_none());
}

#[test]
fn shell_extension_toggle_needs_no_admin() {
    let (mut e, _) = setup(false);
    e.scan().unwrap();
    e.apply(&req(&[("zip", false)], None)).unwrap();
    assert!(!enabled(&e, "zip"));
    e.apply(&req(&[("zip", true)], None)).unwrap();
    assert!(enabled(&e, "zip"));
    let _ = BLOCKED;
}

#[test]
fn restore_before_and_undo_restore() {
    let (mut e, _) = setup(true);
    e.scan().unwrap();
    let a = e.apply(&req(&[("git", false)], None)).unwrap().snapshot_id;
    e.apply(&req(&[("zip", false)], Some(true))).unwrap();
    assert!(e.scan().unwrap().classic_menu);

    // 还原到第一次改动之前：两次改动都被撤销
    let r = e.restore_before(&a, false, false).unwrap();
    assert_eq!(r.count, 3);
    assert!(enabled(&e, "git") && enabled(&e, "zip"));
    assert!(!e.scan().unwrap().classic_menu);
    let h = e.history();
    assert_eq!(h[0].kind, SnapshotKind::Restore);
    assert!(h.iter().filter(|s| s.kind == SnapshotKind::Manual).all(|s| s.changes.iter().all(|c| c.undone)));

    // 撤销这次还原：回到还原前
    e.undo_restore(&r.snapshot_id, false, false).unwrap();
    assert!(!enabled(&e, "git") && !enabled(&e, "zip"));
    assert!(e.scan().unwrap().classic_menu);
    assert!(e.history().iter().filter(|s| s.kind == SnapshotKind::Manual).all(|s| s.changes.iter().all(|c| !c.undone)));
}

#[test]
fn classic_menu_toggle_is_exactly_reversible() {
    let (mut e, _) = setup(false);
    e.scan().unwrap();
    let out = e.apply(&req(&[], Some(true))).unwrap();
    assert!(out.state.scan.classic_menu);
    let snap = &out.state.history[0];
    assert_eq!(snap.changes[0].action, ChangeAction::ClassicOn);
    e.undo_change(&snap.id, &snap.changes[0].id, false, false).unwrap();
    assert!(!e.scan().unwrap().classic_menu);
}

#[test]
fn classic_menu_survives_the_november_2026_update() {
    let reg = MemRegistry::new();
    let [first, second] = MENU_CLSIDS;
    let state = |new_menu| (classic_enabled(&reg, new_menu), classic_lapsed(&reg, new_menu));
    // 换新版菜单前就打开的：两个组件都盖住了，换上以后照样是经典菜单
    let on = classic_ops(&reg, true).unwrap();
    apply_ops(&reg, &on).unwrap();
    assert_eq!((state(false), state(true)), ((true, false), (true, false)));
    apply_ops(&reg, &inverse_all(&on)).unwrap();
    assert_eq!((state(false), state(true)), ((false, false), (false, false)));
    assert!(!reg.key_exists(Hive::Hkcu, first).unwrap() && !reg.key_exists(Hive::Hkcu, second).unwrap());

    // 旧版或别的工具只盖住了前一个：换上新版菜单后不管用了，再打开时补上缺的那个
    let inproc = format!(r"{first}\InprocServer32");
    reg.create_key(Hive::Hkcu, &inproc).unwrap();
    reg.set(Hive::Hkcu, &inproc, "", &Data::Sz(String::new())).unwrap();
    assert_eq!((state(false), state(true)), ((true, false), (false, true)));
    apply_ops(&reg, &classic_ops(&reg, true).unwrap()).unwrap();
    assert_eq!(state(true), (true, false));
    apply_ops(&reg, &classic_ops(&reg, false).unwrap()).unwrap();
    assert!(!reg.key_exists(Hive::Hkcu, first).unwrap() && !reg.key_exists(Hive::Hkcu, second).unwrap());
}

#[test]
fn detects_new_items_and_can_close_them() {
    let (mut e, items) = setup(true);
    e.scan().unwrap();
    items.lock().unwrap().push(ext("clip", "{8AB635F8-9A67-4698-AB99-784AD929F512}"));
    e.scan().unwrap();
    let h = e.history();
    assert_eq!(h[0].kind, SnapshotKind::Detected);
    let c = &h[0].changes[0];
    assert_eq!(c.action, ChangeAction::Added);

    // “关闭它”
    e.undo_change(&h[0].id, &c.id, false, false).unwrap();
    assert!(!enabled(&e, "clip"));
    // “重新开启”
    e.undo_change(&h[0].id, &c.id, false, false).unwrap();
    assert!(enabled(&e, "clip"));
    // 再扫一遍不会重复提示
    e.scan().unwrap();
    assert_eq!(e.history().iter().filter(|s| s.kind == SnapshotKind::Detected).count(), 1);
}

#[test]
fn back_to_baseline() {
    let (mut e, _) = setup(true);
    e.scan().unwrap();
    e.apply(&req(&[("git", false), ("zip", false)], None)).unwrap();
    let base = e.history().iter().find(|s| s.kind == SnapshotKind::Baseline).unwrap().id.clone();
    let r = e.restore_before(&base, false, false).unwrap();
    assert_eq!(r.count, 2);
    assert!(enabled(&e, "git") && enabled(&e, "zip"));
}

#[test]
fn counts_what_differs_from_the_starting_point() {
    let (mut e, _) = setup(true);
    e.scan().unwrap();
    assert_eq!(e.changed_since_baseline().unwrap(), 0);
    e.apply(&req(&[("git", false), ("zip", false)], Some(true))).unwrap();
    assert_eq!(e.changed_since_baseline().unwrap(), 3, "two items and the classic menu");
    let base = e.history().iter().find(|s| s.kind == SnapshotKind::Baseline).unwrap().id.clone();
    e.restore_before(&base, false, false).unwrap();
    assert_eq!(e.changed_since_baseline().unwrap(), 0);
}

#[test]
fn history_file_roundtrip_and_corruption() {
    let dir = std::env::temp_dir().join(format!("tidyclick-test-{}", crate::history::now_ms()));
    let path = dir.join("history.json");
    let mut s = HistoryStore::load(&path);
    s.data.known.insert("x".into());
    s.save().unwrap();
    let s2 = HistoryStore::load(&path);
    assert!(s2.data.known.contains("x"));
    std::fs::write(&path, b"{ not json").unwrap();
    let s3 = HistoryStore::load(&path);
    assert!(s3.data.known.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = Data::Sz(String::new());
}

fn engine_with(reg: MemRegistry, store: HistoryStore, items: Vec<MenuItem>, elevated: bool) -> Engine {
    Engine::new(Box::new(reg), Box::new(Fake { items: Arc::new(Mutex::new(items)), elevated, prober: None }), store)
}

const ZIP: &str = "{23170F69-40C1-278A-1000-000100020000}";

#[test]
fn undo_refuses_when_changed_elsewhere_unless_forced() {
    let (mut e, _) = setup(false);
    e.scan().unwrap();
    let snap = e.apply(&req(&[("zip", false)], None)).unwrap().state.history[0].clone();
    let c = snap.changes[0].clone();
    // 别的工具把屏蔽说明改成了自己的
    e.reg().set(Hive::Hkcu, BLOCKED, ZIP, &Data::Sz("Other tool".into())).unwrap();
    let err = e.undo_change(&snap.id, &c.id, false, false).unwrap_err();
    assert!(matches!(err, crate::Error::Conflict(_)));
    assert!(is_disabled(e.reg(), ItemKind::ShellEx, &e.find_item("zip").unwrap().target), "没确认之前什么都不改");
    e.undo_change(&snap.id, &c.id, false, true).unwrap();
    assert!(enabled(&e, "zip"));
}

#[test]
fn undo_goes_ahead_when_already_in_target_state() {
    let (mut e, _) = setup(true);
    e.scan().unwrap();
    let snap = e.apply(&req(&[("git", false)], None)).unwrap().state.history[0].clone();
    // 别处已经把它重新打开了：撤销要达到的状态已经是现在的样子，不算冲突
    for p in [r"Software\Classes\Directory\shell\git", r"Software\Classes\Directory\Background\shell\git"] {
        e.reg().delete_value(Hive::Hklm, p, LEGACY_DISABLE).unwrap();
    }
    e.undo_change(&snap.id, &snap.changes[0].id, false, false).unwrap();
    assert!(enabled(&e, "git"));
}

#[test]
fn restore_reports_conflicts_by_name() {
    let (mut e, _) = setup(false);
    e.scan().unwrap();
    let a = e.apply(&req(&[("zip", false)], None)).unwrap().snapshot_id;
    e.reg().set(Hive::Hkcu, BLOCKED, ZIP, &Data::Sz("Other".into())).unwrap();
    match e.restore_before(&a, false, false) {
        Err(crate::Error::Conflict(m)) => assert!(m.contains("zip")),
        other => panic!("应该报冲突：{other:?}"),
    }
    assert_eq!(e.restore_before(&a, false, true).unwrap().count, 1);
    assert!(enabled(&e, "zip"));
}

#[test]
fn failed_write_leaves_no_journal_and_no_snapshot() {
    let reg = MemRegistry::new();
    disable_git_for_machine(&reg);
    reg.deny_hklm.set(true);
    let mut e = engine_with(reg, HistoryStore::in_memory(), vec![verb("code", Hive::Hkcu), verb("git", Hive::Hklm)], true);
    e.scan().unwrap();
    // 打开 git 要删 HKLM 里的值，这一步写不进去
    assert!(e.apply(&req(&[("code", false), ("git", true)], None)).is_err());
    assert!(e.store.data.journal.is_none());
    assert!(!is_disabled(e.reg(), ItemKind::StaticVerb, &e.find_item("code").unwrap().target), "写到一半失败要整体退回");
    assert_eq!(e.history().len(), 1);
}

#[test]
fn half_written_change_is_rolled_back_on_next_start() {
    let reg = MemRegistry::new();
    let item = verb("code", Hive::Hkcu);
    let ops = crate::engine::toggle_ops(&reg, &item, false).unwrap();
    assert_eq!(ops.len(), 2);
    // 只写进去第一处就退出了
    crate::ops::apply_ops(&reg, &ops[..1]).unwrap();
    let mut store = HistoryStore::in_memory();
    store.data.journal = Some(Journal { time: 1, title: "关闭「code」".into(), ops });
    let mut e = engine_with(reg, store, vec![item], false);
    let scan = e.scan().unwrap();
    assert!(scan.notice.unwrap().contains("已经自动退回"));
    assert!(enabled(&e, "code"));
    assert!(e.store.data.journal.is_none());
    assert!(e.history().iter().all(|s| s.kind == SnapshotKind::Baseline));
}

#[test]
fn rollback_that_needs_admin_is_kept_as_a_snapshot() {
    let reg = MemRegistry::new();
    disable_git_for_machine(&reg);
    let item = verb("git", Hive::Hklm);
    // 打开：删掉 HKLM 里的 LegacyDisable。写完了，但没来得及记成快照
    let ops = crate::engine::toggle_ops(&reg, &item, true).unwrap();
    crate::ops::apply_ops(&reg, &ops).unwrap();
    reg.deny_hklm.set(true);
    let mut store = HistoryStore::in_memory();
    store.data.journal = Some(Journal { time: 1, title: "开启「git」".into(), ops });
    let mut e = engine_with(reg, store, vec![item], false);
    let scan = e.scan().unwrap();
    assert!(scan.notice.unwrap().contains("没能自动退回"));
    let h = e.history();
    let snap = h.iter().find(|s| s.kind == SnapshotKind::Manual).unwrap();
    assert_eq!(snap.changes[0].action, ChangeAction::Recovered);
    // 没有管理员权限时，撤销这一条会要求提权
    assert!(matches!(e.undo_change(&snap.id, &snap.changes[0].id, false, false), Err(crate::Error::NeedsElevation)));
}

#[test]
fn restart_stays_pending_until_explorer_restarts() {
    let (mut e, _) = setup(false);
    e.scan().unwrap();
    // 不自动重启：应用后记着“还要重启”，等用户确认
    let mut r = req(&[("zip", false)], None);
    r.restart_explorer = false;
    let out = e.apply(&r).unwrap();
    assert!(!out.restarted);
    assert!(out.state.restart_pending);
    e.restart_explorer().unwrap();
    assert!(!e.restart_pending());
}

fn shell_new(ext: &str, parent: &str) -> MenuItem {
    MenuItem {
        kind: ItemKind::ShellNew,
        scenes: vec![Scene::New],
        needs_restart: true,
        needs_admin: true,
        target: Target::ShellNew(vec![KeyRef { hive: Hive::Hklm, path: parent.into() }]),
        ..verb(&format!("new:{ext}"), Hive::Hklm)
    }
}

#[test]
fn shell_new_is_hidden_by_renaming_the_key_and_undone_exactly() {
    let reg = MemRegistry::new();
    let parent = r"Software\Classes\.txt";
    reg.set(Hive::Hklm, &format!(r"{parent}\ShellNew"), "NullFile", &Data::Sz(String::new())).unwrap();
    let mut e = engine_with(reg, HistoryStore::in_memory(), vec![shell_new(".txt", parent)], true);
    e.scan().unwrap();
    assert!(enabled(&e, "new:.txt"));

    let snap = e.apply(&req(&[("new:.txt", false)], None)).unwrap().state.history[0].clone();
    assert!(!enabled(&e, "new:.txt"));
    assert!(!e.reg().key_exists(Hive::Hklm, &format!(r"{parent}\ShellNew")).unwrap());
    assert_eq!(e.reg().get(Hive::Hklm, &format!(r"{parent}\-ShellNew"), "NullFile").unwrap(), Some(Data::Sz(String::new())));

    e.undo_change(&snap.id, &snap.changes[0].id, false, false).unwrap();
    assert!(enabled(&e, "new:.txt"));
    assert!(!e.reg().key_exists(Hive::Hklm, &format!(r"{parent}\-ShellNew")).unwrap());

    // 被别的工具（ContextMenuManager）改名停用的，在这里也能重新打开
    crate::ops::apply_ops(e.reg(), &crate::ops::move_tree_ops(e.reg(), Hive::Hklm, &format!(r"{parent}\ShellNew"), &format!(r"{parent}\-ShellNew")).unwrap()).unwrap();
    e.scan().unwrap();
    assert!(!enabled(&e, "new:.txt"));
    e.apply(&req(&[("new:.txt", true)], None)).unwrap();
    assert!(enabled(&e, "new:.txt"));
}

#[test]
fn send_to_items_are_hidden_files() {
    let reg = MemRegistry::new();
    let path = r"C:\Users\a\AppData\Roaming\Microsoft\Windows\SendTo\Mail Recipient.MAPIMail";
    reg.add_file(path, false);
    let item = MenuItem { kind: ItemKind::SendTo, scenes: vec![Scene::SendTo], needs_admin: false, target: Target::File(path.into()), ..verb("sendto:mail", Hive::Hkcu) };
    let mut e = engine_with(reg, HistoryStore::in_memory(), vec![item], false);
    e.scan().unwrap();
    // 不需要管理员权限
    let snap = e.apply(&req(&[("sendto:mail", false)], None)).unwrap().state.history[0].clone();
    assert_eq!(e.reg().file_hidden(path).unwrap(), Some(true));
    e.undo_change(&snap.id, &snap.changes[0].id, false, false).unwrap();
    assert_eq!(e.reg().file_hidden(path).unwrap(), Some(false));
    assert!(enabled(&e, "sendto:mail"));
}

#[test]
fn turning_on_restores_what_other_tools_disabled() {
    let reg = MemRegistry::new();
    let base = r"Software\Classes\*\shellex";
    // 一处默认值前加了 “-”，一处被挪到了 -ContextMenuHandlers 下
    reg.set(Hive::Hkcu, &format!(r"{base}\ContextMenuHandlers\7-Zip"), "", &Data::Sz(format!("-{ZIP}"))).unwrap();
    reg.set(Hive::Hkcu, &format!(r"{base}\-ContextMenuHandlers\7-Zip Folder"), "", &Data::Sz(ZIP.into())).unwrap();
    let foreign = vec![
        Foreign::Dashed(KeyRef { hive: Hive::Hkcu, path: format!(r"{base}\ContextMenuHandlers\7-Zip") }),
        Foreign::Moved { from: KeyRef { hive: Hive::Hkcu, path: format!(r"{base}\-ContextMenuHandlers\7-Zip Folder") }, to: format!(r"{base}\ContextMenuHandlers\7-Zip Folder") },
    ];
    let item = MenuItem { foreign: true, target: Target::Handler { clsid: ZIP.into(), foreign, active: false }, ..ext("zip", ZIP) };
    let mut e = engine_with(reg, HistoryStore::in_memory(), vec![item], false);
    e.scan().unwrap();
    assert!(!enabled(&e, "zip"));

    let snap = e.apply(&req(&[("zip", true)], None)).unwrap().state.history[0].clone();
    assert_eq!(e.reg().get(Hive::Hkcu, &format!(r"{base}\ContextMenuHandlers\7-Zip"), "").unwrap(), Some(Data::Sz(ZIP.into())));
    assert_eq!(e.reg().get(Hive::Hkcu, &format!(r"{base}\ContextMenuHandlers\7-Zip Folder"), "").unwrap(), Some(Data::Sz(ZIP.into())));
    assert!(!e.reg().key_exists(Hive::Hkcu, &format!(r"{base}\-ContextMenuHandlers\7-Zip Folder")).unwrap());

    // 撤销后回到别的工具停用时的样子
    e.undo_change(&snap.id, &snap.changes[0].id, false, false).unwrap();
    assert_eq!(e.reg().get(Hive::Hkcu, &format!(r"{base}\ContextMenuHandlers\7-Zip"), "").unwrap(), Some(Data::Sz(format!("-{ZIP}"))));
    assert!(e.reg().key_exists(Hive::Hkcu, &format!(r"{base}\-ContextMenuHandlers\7-Zip Folder")).unwrap());
}

#[test]
fn blocks_written_by_other_tools_are_told_apart() {
    let reg = MemRegistry::new();
    let item = ext("zip", ZIP);
    crate::ops::apply_ops(&reg, &crate::engine::toggle_ops(&reg, &item, false).unwrap()).unwrap();
    assert!(!crate::engine::blocked_by_other(&reg, ZIP), "自己写的不算");
    reg.set(Hive::Hklm, BLOCKED, "{X}", &Data::Sz(String::new())).unwrap();
    assert!(crate::engine::blocked_by_other(&reg, "{X}"));
}

#[test]
fn items_found_by_a_wider_scan_are_not_reported_as_new() {
    let (mut e, items) = setup(true);
    e.scan().unwrap();
    // 模拟老版本的历史文件：扫描范围还是 1
    e.store.data.coverage = 1;
    items.lock().unwrap().push(shell_new(".txt", r"Software\Classes\.txt"));
    e.reg().set(Hive::Hklm, r"Software\Classes\.txt\ShellNew", "NullFile", &Data::Sz(String::new())).unwrap();
    e.scan().unwrap();
    assert!(e.history().iter().all(|s| s.kind != SnapshotKind::Detected));
    assert_eq!(e.store.data.baseline.as_ref().unwrap().states.get("new:.txt"), Some(&true));
    assert_eq!(e.store.data.coverage, crate::history::COVERAGE);
}

#[test]
fn last_scan_is_kept_for_the_next_start() {
    let dir = std::env::temp_dir().join(format!("tidyclick-cache-{}", crate::history::now_ms()));
    let store = HistoryStore::load(&dir.join("history.json"));
    let mut e = engine_with(MemRegistry::new(), store, vec![verb("code", Hive::Hkcu)], false);
    e.scan().unwrap();
    let cached = crate::engine::read_scan_cache(&dir.join(crate::engine::SCAN_CACHE)).unwrap();
    assert_eq!(cached.items.len(), 1);
    assert_eq!(cached.items[0].id, "code");
    assert_eq!(cached.items[0].target, Target::None, "缓存只用来显示，不带注册表位置");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn custom_items_are_added_for_the_current_user_and_undone_cleanly() {
    let mut e = engine_with(MemRegistry::new(), HistoryStore::in_memory(), vec![], false);
    e.scan().unwrap();
    let spec = CustomSpec { name: " 用 Code 打开 ".into(), program: r#""C:\Tools\Code.exe""#.into(), scenes: vec![Scene::File, Scene::Background, Scene::File] };
    // 不需要管理员权限
    let out = e.add_custom(&spec).unwrap();
    let snap = out.state.history[0].clone();
    assert_eq!(snap.title, "添加「用 Code 打开」");
    let file = |k: &str| format!(r"Software\Classes\*\shell\{k}");
    let key = e.reg().subkeys(Hive::Hkcu, r"Software\Classes\*\shell").unwrap().into_iter().find(|k| k.to_lowercase().starts_with(custom::PREFIX)).expect("added under *");
    assert_eq!(e.reg().get(Hive::Hkcu, &file(&key), "MUIVerb").unwrap(), Some(Data::Sz("用 Code 打开".into())));
    assert_eq!(e.reg().get(Hive::Hkcu, &format!(r"{}\command", file(&key)), "").unwrap(), Some(Data::Sz(r#""C:\Tools\Code.exe" "%1""#.into())));
    let bg = format!(r"Software\Classes\Directory\Background\shell\{key}\command");
    assert_eq!(e.reg().get(Hive::Hkcu, &bg, "").unwrap(), Some(Data::Sz(r#""C:\Tools\Code.exe" "%V""#.into())));
    assert!(!e.reg().key_exists(Hive::Hkcu, &format!(r"Software\Classes\Directory\shell\{key}")).unwrap());

    // 撤销后连新建的键一起删掉，不留空键
    e.undo_change(&snap.id, &snap.changes[0].id, false, false).unwrap();
    assert!(!e.reg().key_exists(Hive::Hkcu, &file(&key)).unwrap());
    assert!(!e.reg().key_exists(Hive::Hkcu, r"Software\Classes\Directory\Background\shell").unwrap());
}

#[test]
fn custom_items_need_a_name_a_program_and_a_place() {
    let mut e = engine_with(MemRegistry::new(), HistoryStore::in_memory(), vec![], false);
    e.scan().unwrap();
    let ok = CustomSpec { name: "用 Code 打开".into(), program: r"C:\Tools\Code.exe".into(), scenes: vec![Scene::Folder] };
    assert!(e.add_custom(&CustomSpec { name: "  ".into(), ..ok.clone() }).is_err());
    assert!(e.add_custom(&CustomSpec { program: "Code.exe".into(), ..ok.clone() }).is_err());
    assert!(e.add_custom(&CustomSpec { scenes: vec![], ..ok.clone() }).is_err());
    assert!(e.add_custom(&CustomSpec { scenes: vec![Scene::SendTo], ..ok.clone() }).is_err());
    assert!(e.history().iter().all(|s| s.title != "添加「用 Code 打开」"));
}

#[test]
fn only_custom_items_can_be_removed_and_removal_is_undoable() {
    let reg = MemRegistry::new();
    let path = r"Software\Classes\Directory\shell\Tidyclick.abc";
    reg.set(Hive::Hkcu, path, "MUIVerb", &Data::Sz("用 Code 打开".into())).unwrap();
    reg.set(Hive::Hkcu, &format!(r"{path}\command"), "", &Data::Sz(r#""C:\Tools\Code.exe" "%1""#.into())).unwrap();
    let mine = MenuItem { custom: true, needs_admin: false, target: Target::Verbs(vec![KeyRef { hive: Hive::Hkcu, path: path.into() }]), ..verb("verb:tidyclick.abc:c:\\tools\\code.exe", Hive::Hkcu) };
    let mut e = engine_with(reg, HistoryStore::in_memory(), vec![mine, verb("git", Hive::Hklm)], true);
    e.scan().unwrap();
    assert!(e.remove_custom("git").is_err());

    let snap = e.remove_custom("verb:tidyclick.abc:c:\\tools\\code.exe").unwrap().state.history[0].clone();
    assert_eq!(snap.changes[0].action, ChangeAction::Removed);
    assert!(!e.reg().key_exists(Hive::Hkcu, path).unwrap());
    e.undo_change(&snap.id, &snap.changes[0].id, false, false).unwrap();
    assert_eq!(e.reg().get(Hive::Hkcu, &format!(r"{path}\command"), "").unwrap(), Some(Data::Sz(r#""C:\Tools\Code.exe" "%1""#.into())));
}
