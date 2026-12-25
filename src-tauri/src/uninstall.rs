//! 卸载时由安装程序调用（tidyclick.exe --restore-initial，见 windows/hooks.nsh）：
//! 和第一次使用 Tidyclick 时相比有不一样的，问用户要不要恢复；要的话把开关恢复成那时的样子，
//! 再删掉在 Tidyclick 里添加的菜单项。不打开窗口，做完就退出。

use tidyclick_core::history::{HistoryStore, SnapshotKind};
use tidyclick_core::lang::{chinese, local};
use tidyclick_core::win::instance::{self, Acquire};
use tidyclick_core::win::{shell, user, WinPlatform, WinRegistry};
use tidyclick_core::{Engine, Error, Result};

pub const ARG: &str = "--restore-initial";

/// 返回进程退出码
pub fn run() -> i32 {
    let title = local("恢复右键菜单", "Restore context menus");
    // 正在运行的 Tidyclick 会和我们同时写历史。卸载程序接下来会请用户关掉它
    if !matches!(instance::acquire(), Acquire::First) {
        shell::message_box(title, local("Tidyclick 正在运行，这次没有恢复右键菜单。关掉 Tidyclick 后再卸载一次就会询问。", "Tidyclick is running, so the context menus were not restored. Close Tidyclick and uninstall again to be asked."), false);
        return 2;
    }
    let Some(dir) = crate::data::dir() else { return 0 };
    // 从来没扫描过：没改过什么
    if !dir.join("history.json").exists() {
        return 0;
    }
    let mut engine = Engine::new(Box::new(WinRegistry), Box::new(WinPlatform::new(Some(dir.join("titles.json")))), HistoryStore::load(&dir.join("history.json")));
    let custom = match plan(&mut engine) {
        Ok((0, custom)) if custom.is_empty() => return 0,
        Ok((changed, custom)) => {
            let n = changed + custom.len();
            let text = if chinese() {
                format!("和第一次使用 Tidyclick 时相比，右键菜单有 {n} 处不一样（关掉的项、添加的项）。\n\n要恢复成那时的样子吗？")
            } else {
                format!("{n} context menu change(s) were made since you first used Tidyclick (entries turned off or added).\n\nRestore the menus to how they were?")
            };
            if !shell::ask(title, &text) {
                return 0;
            }
            custom
        }
        Err(e) => return failed(title, &e),
    };
    match restore(&mut engine, &custom) {
        Ok(()) => {
            shell::notify_assoc_changed();
            let text = local("右键菜单已恢复。有些改动要在重启资源管理器或重新登录后才生效。", "The context menus were restored. Some changes take effect after File Explorer restarts or you sign in again.");
            shell::message_box(title, text, false);
            0
        }
        // 有系统级的项：以管理员身份再来一次（用户已经答应过了，不再问）
        Err(Error::NeedsElevation) if !shell::is_elevated() => {
            instance::release();
            let mut args = format!("{ARG} --confirmed");
            if let Some(sid) = user::current_sid() {
                args.push_str(&format!(" {}{sid}", tidyclick_core::user::FOR_USER));
            }
            match shell::run_elevated_and_wait(&args) {
                Ok(code) => code as i32,
                Err(e) => failed(title, &e),
            }
        }
        Err(e) => failed(title, &e),
    }
}

/// 以管理员身份再来的那一次：不再问，直接恢复
pub fn run_confirmed() -> i32 {
    let title = local("恢复右键菜单", "Restore context menus");
    let Some(dir) = crate::data::dir() else { return 0 };
    let mut engine = Engine::new(Box::new(WinRegistry), Box::new(WinPlatform::new(Some(dir.join("titles.json")))), HistoryStore::load(&dir.join("history.json")));
    let result = plan(&mut engine).and_then(|(_, custom)| restore(&mut engine, &custom));
    match result {
        Ok(()) => {
            shell::notify_assoc_changed();
            shell::message_box(title, local("右键菜单已恢复。有些改动要在重启资源管理器或重新登录后才生效。", "The context menus were restored. Some changes take effect after File Explorer restarts or you sign in again."), false);
            0
        }
        Err(e) => failed(title, &e),
    }
}

/// 有几项开关和当初不一样，以及在 Tidyclick 里添加的项
fn plan(engine: &mut Engine) -> Result<(usize, Vec<String>)> {
    let scan = engine.scan()?;
    let custom = scan.items.iter().filter(|i| i.custom).map(|i| i.id.clone()).collect();
    Ok((engine.changed_since_baseline()?, custom))
}

fn restore(engine: &mut Engine, custom: &[String]) -> Result<()> {
    if engine.changed_since_baseline()? > 0 {
        if let Some(base) = engine.history().iter().find(|s| s.kind == SnapshotKind::Baseline).map(|s| s.id.clone()) {
            engine.restore_before(&base, false, true)?;
        }
    }
    for id in custom {
        engine.remove_custom(id)?;
    }
    Ok(())
}

fn failed(title: &str, e: &Error) -> i32 {
    let text = if chinese() {
        format!("没能恢复右键菜单：{e}\n\n可以先打开 Tidyclick，在快照里选“回到最初状态”，再卸载。")
    } else {
        format!("The context menus could not be restored: {e}\n\nYou can open Tidyclick, choose “Back to the start” in Snapshots, then uninstall.")
    };
    shell::message_box(title, &text, true);
    1
}
