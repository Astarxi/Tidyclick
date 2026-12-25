//! 以别的账户的管理员身份运行时，找出桌面上登录的那个人（为什么要这样见 crate::user）。
//!
//! 他的注册表挂在 HKEY_USERS\<SID> 下（reg::root 会把“当前用户”换成它），
//! AppData 的位置记在那里的 Volatile Environment 里（历史文件、“发送到”文件夹都放回他那里）。

use std::path::PathBuf;
use std::sync::OnceLock;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
use winreg::enums::{HKEY_USERS, KEY_READ, KEY_WOW64_64KEY};
use winreg::RegKey;

use crate::user::{sid_to_string, valid_user_sid};
use crate::win::reg::get_str;
use crate::win::shell;

pub struct OtherUser {
    pub sid: String,
    /// 登录名，界面上显示“改的是 X 的菜单”
    pub name: String,
    /// 他的 %APPDATA%
    pub appdata: Option<PathBuf>,
}

static OTHER: OnceLock<Option<OtherUser>> = OnceLock::new();

/// 启动时、扫描和读写历史之前调用一次。
/// asked：普通权限的那个实例以管理员身份重新打开自己时带过来的 SID（见 shell::relaunch_elevated）
pub fn init(asked: Option<&str>) {
    OTHER.get_or_init(|| detect(asked));
}

/// 以别的账户运行时才有
pub fn other() -> Option<&'static OtherUser> {
    OTHER.get().and_then(Option::as_ref)
}

pub fn sid() -> Option<&'static str> {
    other().map(|o| o.sid.as_str())
}

/// 我们自己是谁
pub fn current_sid() -> Option<String> {
    unsafe { token_sid(GetCurrentProcess()) }
}

fn detect(asked: Option<&str>) -> Option<OtherUser> {
    // 普通权限的程序本来就只能改自己的
    if !shell::is_elevated() {
        return None;
    }
    let me = current_sid()?;
    // 没带参数（比如直接右键“以管理员身份运行”）时看桌面是谁的
    let them = asked.map(str::to_string).or_else(shell_user).filter(|s| valid_user_sid(s))?;
    if them.eq_ignore_ascii_case(&me) {
        return None;
    }
    // 他得是已经登录的：HKEY_USERS 下有他的这一块
    let hive = RegKey::predef(HKEY_USERS).open_subkey_with_flags(&them, KEY_READ | KEY_WOW64_64KEY).ok()?;
    let env = hive.open_subkey_with_flags("Volatile Environment", KEY_READ | KEY_WOW64_64KEY).ok();
    let read = |name: &str| env.as_ref().and_then(|k| get_str(k, name)).filter(|s| !s.is_empty());
    Some(OtherUser { name: read("USERNAME").unwrap_or_else(|| them.clone()), appdata: read("APPDATA").map(PathBuf::from), sid: them })
}

/// 桌面（资源管理器）是谁的。别的账户的进程可能打不开，打不开就算了
fn shell_user() -> Option<String> {
    let pid = shell::shell_pid()?;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let sid = token_sid(process);
        let _ = CloseHandle(process);
        sid
    }
}

unsafe fn token_sid(process: HANDLE) -> Option<String> {
    let mut token = HANDLE::default();
    OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
    let mut len = 0u32;
    let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
    // TOKEN_USER 开头是指针，按 8 字节对齐分配
    let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
    let ok = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), len, &mut len).is_ok();
    let _ = CloseHandle(token);
    if !ok {
        return None;
    }
    let sid = (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid.0 as *const u8;
    if sid.is_null() {
        return None;
    }
    let count = (*sid.add(1) as usize).min(15);
    sid_to_string(std::slice::from_raw_parts(sid, 8 + 4 * count))
}
