//! 数据放在哪：历史、扫描缓存、标题缓存在 %APPDATA%\<应用标识>，日志和界面设置在 %LOCALAPPDATA%\<应用标识>。

use std::path::PathBuf;

/// 和 tauri.conf.json 里的 identifier 一致（启动时会核对）
pub const IDENTIFIER: &str = "io.github.astarxi.tidyclick";
/// 0.2 及以前用的应用标识
const OLD_IDENTIFIER: &str = "io.github.tidyclick";

/// %APPDATA%。以别的账户的管理员身份运行时是桌面上登录的那个人的（见 tidyclick_core::user），
/// 他平时用普通权限打开时看到的是同一份历史
fn roaming() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(user) = tidyclick_core::win::user::other() {
            return user.appdata.clone();
        }
    }
    std::env::var_os("APPDATA").map(PathBuf::from)
}

fn local() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

/// 历史、扫描缓存、标题缓存
pub fn dir() -> Option<PathBuf> {
    roaming().map(|d| d.join(IDENTIFIER))
}

/// 启动出错时 Tauri 还没起来，所以自己拼路径
pub fn log_dir() -> PathBuf {
    local().join(IDENTIFIER).join("logs")
}

/// 把旧标识下的数据搬到新标识下，只搬一次。搬不动（比如旧版本正开着）就下次再试，什么也不丢
pub fn migrate() {
    for base in [roaming(), Some(local())].into_iter().flatten() {
        let (old, new) = (base.join(OLD_IDENTIFIER), base.join(IDENTIFIER));
        if old.is_dir() && !new.exists() {
            let _ = std::fs::rename(&old, &new);
        }
    }
}
