//! 系统界面语言。系统自带的提示框、菜单项的内置名字跟着它走，和 Windows 自己显示的一致；
//! Tidyclick 窗口里的文字由前端按用户选的语言翻译。

use std::sync::OnceLock;

/// Windows 的显示语言是不是中文
pub fn chinese() -> bool {
    static ZH: OnceLock<bool> = OnceLock::new();
    *ZH.get_or_init(detect)
}

/// 按系统语言挑一句
pub fn local(zh: &'static str, en: &'static str) -> &'static str {
    if chinese() {
        zh
    } else {
        en
    }
}

#[cfg(windows)]
fn detect() -> bool {
    crate::win::shell::ui_is_chinese()
}

#[cfg(not(windows))]
fn detect() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).is_none_or(|v| v.starts_with("zh"))
}
