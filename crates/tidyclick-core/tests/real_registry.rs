//! 真的读写注册表、真的问资源管理器菜单里有什么的测试。
//!
//! 只在 GitHub 的一次性虚拟机里跑（见 .github/workflows/ci.yml 的 registry 任务）：
//! 默认被忽略，而且没设 TIDYCLICK_REGISTRY_TESTS=1 时什么也不做，免得在自己电脑上误跑改了菜单。
//! 菜单里有什么，用 Shell.Application 的 Verbs() 问，它和右键菜单走的是同一套代码。
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;

use tidyclick_core::custom::CustomSpec;
use tidyclick_core::history::HistoryStore;
use tidyclick_core::model::{ApplyRequest, ItemKind, MenuItem, PendingChange, Scene, ScanResult};
use tidyclick_core::ops::{Hive, Registry};
use tidyclick_core::win::{WinPlatform, WinRegistry};
use tidyclick_core::Engine;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

fn allowed() -> bool {
    let ok = std::env::var("TIDYCLICK_REGISTRY_TESTS").as_deref() == Ok("1");
    if !ok {
        eprintln!("skipped: set TIDYCLICK_REGISTRY_TESTS=1 (only in a throwaway VM)");
    }
    ok
}

fn predef(hive: Hive) -> RegKey {
    RegKey::predef(match hive {
        Hive::Hkcu => HKEY_CURRENT_USER,
        Hive::Hklm => HKEY_LOCAL_MACHINE,
    })
}

/// 测试结束（包括失败）时删掉建过的键和文件
struct Cleanup {
    keys: Vec<(Hive, String)>,
    files: Vec<PathBuf>,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        for (hive, path) in &self.keys {
            let _ = predef(*hive).delete_subkey_all(path);
        }
        for f in &self.files {
            let _ = std::fs::remove_file(f);
        }
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tidyclick-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample_file() -> PathBuf {
    let f = temp_dir("menu").join("sample.txt");
    std::fs::write(&f, "hello").unwrap();
    f
}

/// 右键这个文件时，经典菜单里有哪些项（去掉 & 快捷键标记）
fn menu(file: &Path) -> Vec<String> {
    let script = format!(
        "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $s = New-Object -ComObject Shell.Application; \
         $s.NameSpace('{}').ParseName('{}').Verbs() | ForEach-Object {{ $_.Name }}",
        file.parent().unwrap().display(),
        file.file_name().unwrap().to_string_lossy()
    );
    let out = Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &script]).output().expect("run powershell");
    assert!(out.status.success(), "powershell failed: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).lines().map(|l| l.replace('&', "").trim().to_string()).filter(|l| !l.is_empty()).collect()
}

fn shows(file: &Path, label: &str) -> bool {
    menu(file).iter().any(|v| v == label)
}

fn engine(dir: &Path) -> Engine {
    Engine::new(Box::new(WinRegistry), Box::new(WinPlatform::new(None)), HistoryStore::load(&dir.join("history.json")))
}

fn off(item: &MenuItem) -> ApplyRequest {
    ApplyRequest { changes: vec![PendingChange { item_id: item.id.clone(), enabled: false }], classic_menu: None, restart_explorer: false }
}

fn find_at<'a>(scan: &'a ScanResult, key: &str) -> &'a MenuItem {
    scan.items.iter().find(|i| i.locations.iter().any(|l| l.ends_with(key))).unwrap_or_else(|| panic!("scan did not find {key}"))
}

/// 建一个静态命令：*\shell\<verb>，显示 label，用记事本打开
fn add_verb(hive: Hive, verb: &str, label: &str) -> String {
    let key = format!(r"Software\Classes\*\shell\{verb}");
    let (k, _) = predef(hive).create_subkey(&key).unwrap();
    k.set_value("", &label).unwrap();
    let (c, _) = k.create_subkey("command").unwrap();
    c.set_value("", &r#"notepad.exe "%1""#).unwrap();
    key
}

fn summary(line: &str) {
    println!("{line}");
    if let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(path) {
            let _ = writeln!(f, "- {line}");
        }
    }
}

/// 关掉、撤销、再关掉、再打开一个静态命令。关闭一律写在当前用户下（系统级的命令也是），
/// 菜单里跟着消失、再出现，原来的值一个不差，为隐藏建的键也不留
fn verb_round_trip(hive: Hive, verb: &str, label: &str) {
    let key = add_verb(hive, verb, label);
    let _cleanup = Cleanup { keys: vec![(hive, key.clone()), (Hive::Hkcu, key.clone())], files: vec![] };
    let file = sample_file();
    assert!(shows(&file, label), "the new verb should be in the menu: {:?}", menu(&file));
    let before = WinRegistry.values(hive, &key).unwrap();
    let user_key_before = WinRegistry.key_exists(Hive::Hkcu, &key).unwrap();

    let dir = temp_dir(verb);
    let mut e = engine(&dir);
    let scan = e.scan().unwrap();
    let item = find_at(&scan, &key).clone();
    assert!(item.enabled);
    assert_eq!(item.kind, ItemKind::StaticVerb);
    assert!(!item.needs_admin, "hiding is written for the current user, so no admin rights are needed");

    let out = e.apply(&off(&item)).unwrap();
    assert!(WinRegistry.get(Hive::Hkcu, &key, "LegacyDisable").unwrap().is_some(), "LegacyDisable written for the current user");
    if hive == Hive::Hklm {
        assert_eq!(WinRegistry.values(hive, &key).unwrap(), before, "the machine-wide verb is left alone");
    }
    assert!(!shows(&file, label), "a disabled verb should leave the menu");
    let rescan = e.scan().unwrap();
    assert!(!rescan.find(&item.id).unwrap().enabled);
    assert_eq!(rescan.items.iter().filter(|i| i.locations.iter().any(|l| l.ends_with(&key))).count(), 1, "the hiding key is not listed as an item of its own");

    let snap = out.state.history.iter().find(|s| s.id == out.snapshot_id).unwrap().clone();
    e.undo_change(&snap.id, &snap.changes[0].id, false, false).unwrap();
    assert_eq!(WinRegistry.values(hive, &key).unwrap(), before, "undo puts every value back exactly");
    assert_eq!(WinRegistry.key_exists(Hive::Hkcu, &key).unwrap(), user_key_before, "undo removes the key it created");
    assert!(shows(&file, label), "undo brings the verb back");

    // 关掉后用开关重新打开（不是撤销），也一样干净
    e.apply(&off(&item)).unwrap();
    let on = ApplyRequest { changes: vec![PendingChange { item_id: item.id.clone(), enabled: true }], classic_menu: None, restart_explorer: false };
    e.apply(&on).unwrap();
    assert_eq!(WinRegistry.values(hive, &key).unwrap(), before);
    assert_eq!(WinRegistry.key_exists(Hive::Hkcu, &key).unwrap(), user_key_before);
    assert!(shows(&file, label));

    // 历史存进了文件，重新打开还在
    assert!(engine(&dir).history().iter().any(|s| s.id == snap.id));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "writes the real registry; runs in a throwaway CI VM"]
fn user_verb_is_hidden_and_restored() {
    if allowed() {
        verb_round_trip(Hive::Hkcu, "TidyclickTestUser", "Tidyclick user verb");
    }
}

/// 系统级（HKLM）的命令：在当前用户下建一个只有 LegacyDisable 的同名键就能隐藏（P2-12）
#[test]
#[ignore = "writes the real registry; runs in a throwaway CI VM"]
fn machine_verb_is_hidden_for_the_current_user() {
    if allowed() {
        verb_round_trip(Hive::Hklm, "TidyclickTestMachine", "Tidyclick machine verb");
        summary(&format!("Machine-wide verb hidden for the current user only, on build {}", tidyclick_core::win::os_info().build));
    }
}

#[test]
#[ignore = "writes the real registry; runs in a throwaway CI VM"]
fn custom_item_appears_and_undo_removes_it() {
    if !allowed() {
        return;
    }
    let dir = temp_dir("custom");
    let mut e = engine(&dir);
    e.scan().unwrap();
    let windir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let label = "Tidyclick custom item";
    let spec = CustomSpec { name: label.into(), program: format!(r"{windir}\System32\notepad.exe"), scenes: vec![Scene::File] };
    let out = e.add_custom(&spec).unwrap();
    let key = WinRegistry
        .subkeys(Hive::Hkcu, r"Software\Classes\*\shell")
        .unwrap()
        .into_iter()
        .find(|k| k.to_lowercase().starts_with(tidyclick_core::custom::PREFIX))
        .expect("custom key under *\\shell");
    let path = format!(r"Software\Classes\*\shell\{key}");
    let _cleanup = Cleanup { keys: vec![(Hive::Hkcu, path.clone())], files: vec![] };
    let file = sample_file();
    assert!(shows(&file, label), "custom item in the menu: {:?}", menu(&file));

    let snap = out.state.history.iter().find(|s| s.id == out.snapshot_id).unwrap().clone();
    e.undo_change(&snap.id, &snap.changes[0].id, false, false).unwrap();
    assert!(!WinRegistry.key_exists(Hive::Hkcu, &path).unwrap(), "undo deletes the key it created");
    assert!(!shows(&file, label));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "writes the real registry; runs in a throwaway CI VM"]
fn send_to_entry_is_hidden_and_restored() {
    if !allowed() {
        return;
    }
    let sendto = tidyclick_core::win::sendto::send_to_dir().expect("SendTo folder");
    let target = sendto.join("Tidyclick test target.txt");
    std::fs::write(&target, "").unwrap();
    let _cleanup = Cleanup { keys: vec![], files: vec![target.clone()] };

    let dir = temp_dir("sendto");
    let mut e = engine(&dir);
    let scan = e.scan().unwrap();
    let item = scan.items.iter().find(|i| i.kind == ItemKind::SendTo && i.name.starts_with("Tidyclick test target")).expect("SendTo item").clone();
    let hidden = || WinRegistry.file_hidden(&target.to_string_lossy()).unwrap().unwrap();
    assert!(!hidden());
    let out = e.apply(&off(&item)).unwrap();
    assert!(hidden(), "turning it off hides the file");
    let snap = out.state.history.iter().find(|s| s.id == out.snapshot_id).unwrap().clone();
    e.undo_change(&snap.id, &snap.changes[0].id, false, false).unwrap();
    assert!(!hidden(), "undo shows it again");
    let _ = std::fs::remove_dir_all(dir);
}

/// P1-8：在这台机器的 Windows 上完整扫一遍，把结果写进摘要。windows-2022（Server 2022）是 GitHub 上最接近 Windows 10 的系统，资源管理器和右键菜单都是 Win10 那一套
#[test]
#[ignore = "reads the real registry; runs in a throwaway CI VM"]
fn full_scan_works_on_this_windows() {
    if !allowed() {
        return;
    }
    let dir = temp_dir("scan");
    let mut e = engine(&dir);
    let start = std::time::Instant::now();
    let scan = e.scan().unwrap();
    let took = start.elapsed().as_millis();
    let count = |k: ItemKind| scan.items.iter().filter(|i| i.kind == k).count();
    summary(&format!(
        "Scan on build {} (win11 = {}): {} items in {took} ms; static verbs {}, shell extensions {}, packaged {}, New {}, Send to {}",
        scan.os.build,
        scan.os.win11,
        scan.items.len(),
        count(ItemKind::StaticVerb),
        count(ItemKind::ShellEx),
        count(ItemKind::Packaged),
        count(ItemKind::ShellNew),
        count(ItemKind::SendTo)
    ));
    assert!(scan.items.len() > 5, "a stock Windows has more than a handful of menu items");
    assert!(scan.items.iter().all(|i| !i.name.trim().is_empty()), "every item has a name");
    assert!(!scan.classic_menu || scan.os.win11);
    assert_eq!(e.history().len(), 1, "first scan records the starting point");
    let _ = std::fs::remove_dir_all(dir);
}

/// 关掉一个系统自带的 Shell 扩展：写进当前用户的 Blocked 列表，撤销后拿掉
#[test]
#[ignore = "writes the real registry; runs in a throwaway CI VM"]
fn shell_extension_is_blocked_and_unblocked() {
    if !allowed() {
        return;
    }
    let dir = temp_dir("shellex");
    let mut e = engine(&dir);
    let scan = e.scan().unwrap();
    let Some(item) = scan.items.iter().find(|i| i.kind == ItemKind::ShellEx && i.enabled && !i.needs_admin).cloned() else {
        summary("No shell extension that can be turned off without admin rights on this image; skipped");
        return;
    };
    let blocked = r"Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked";
    let before = WinRegistry.values(Hive::Hkcu, blocked).unwrap_or_default();
    let out = e.apply(&off(&item)).unwrap();
    assert!(!e.scan().unwrap().find(&item.id).unwrap().enabled);
    assert!(WinRegistry.values(Hive::Hkcu, blocked).unwrap().len() > before.len(), "a CLSID was added to Blocked");
    let snap = out.state.history.iter().find(|s| s.id == out.snapshot_id).unwrap().clone();
    e.undo_change(&snap.id, &snap.changes[0].id, false, false).unwrap();
    assert_eq!(WinRegistry.values(Hive::Hkcu, blocked).unwrap_or_default(), before);
    assert!(e.scan().unwrap().find(&item.id).unwrap().enabled);
    let _ = std::fs::remove_dir_all(dir);
}
