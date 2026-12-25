//! 出错时留下记录：程序崩溃或者打不开时，把原因写进 crash.log，并在主线程上弹窗告诉用户，
//! 而不是一声不响地消失。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

static LOG: OnceLock<PathBuf> = OnceLock::new();
static MAIN_THREAD: OnceLock<std::thread::ThreadId> = OnceLock::new();

/// 日志超过这个大小就把旧的挪到 crash.old.log
const MAX_LOG: u64 = 256 * 1024;

/// 装上崩溃处理。要在主线程上、尽早调用。log_dir 一般是 %LOCALAPPDATA%\io.github.astarxi.tidyclick\logs
pub fn install(log_dir: &Path) {
    let _ = LOG.set(log_dir.join("crash.log"));
    let _ = MAIN_THREAD.set(std::thread::current().id());
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = payload(info.payload());
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("未命名").to_string();
        let bt = std::backtrace::Backtrace::force_capture();
        write_log(&format!("程序出错（线程 {thread}）：{msg}\n位置：{at}\n{bt}"));
        // 后台线程出错会作为普通错误显示在界面上，只有主线程出错才需要弹窗
        if on_main_thread() {
            show_error(crate::lang::local("Tidyclick 遇到问题，需要关闭", "Tidyclick ran into a problem and needs to close"), &msg);
        }
        default(info);
    }));
}

pub fn log_path() -> Option<&'static Path> {
    LOG.get().map(PathBuf::as_path)
}

fn on_main_thread() -> bool {
    MAIN_THREAD.get().is_some_and(|id| *id == std::thread::current().id())
}

pub fn payload(p: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "未知错误".into()
    }
}

/// 追加一条记录。写不进去就算了，不能因为记日志再出错。
pub fn write_log(text: &str) {
    let Some(path) = LOG.get() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_LOG) {
        let _ = std::fs::rename(path, path.with_extension("old.log"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{}] Tidyclick {}\n{}\n", timestamp(), env!("CARGO_PKG_VERSION"), text.trim_end());
    }
}

/// 记下错误，并弹窗告诉用户。弹窗会一直等到用户点“确定”。
pub fn report(title: &str, detail: &str) {
    write_log(&format!("{title}：{detail}"));
    show_error(title, detail);
}

fn show_error(title: &str, detail: &str) {
    let zh = crate::lang::chinese();
    let mut text = format!("{title}{}\n\n{detail}", if zh { "。" } else { "." });
    if let Some(p) = log_path() {
        text.push_str(if zh { "\n\n详细信息已记录在：\n" } else { "\n\nDetails were saved to:\n" });
        text.push_str(&p.display().to_string());
    }
    #[cfg(windows)]
    crate::win::shell::message_box("Tidyclick", &text, true);
    #[cfg(not(windows))]
    eprintln!("{text}");
}

/// 2026-12-13 06:48:00 UTC
pub fn timestamp() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    format_utc(secs)
}

pub fn format_utc(secs: u64) -> String {
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    let rem = secs % 86_400;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// 从 1970-01-01 起的天数换成年月日（Howard Hinnant 的算法）
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc_dates() {
        assert_eq!(format_utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(format_utc(951_782_400), "2000-02-29 00:00:00 UTC");
        assert_eq!(format_utc(1_797_000_000), "2026-12-11 14:40:00 UTC");
    }

    #[test]
    fn reads_panic_payloads() {
        let a: Box<dyn std::any::Any + Send> = Box::new("坏了");
        let b: Box<dyn std::any::Any + Send> = Box::new(String::from("也坏了"));
        let c: Box<dyn std::any::Any + Send> = Box::new(42);
        assert_eq!(payload(&*a), "坏了");
        assert_eq!(payload(&*b), "也坏了");
        assert_eq!(payload(&*c), "未知错误");
    }
}
