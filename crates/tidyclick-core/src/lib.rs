//! Tidyclick 的核心：读取、开关、撤销 Windows 右键菜单项。
//!
//! - 经典静态命令：在命令键上加 `LegacyDisable`（系统自带的隐藏方式，不删任何东西）
//! - 经典 Shell 扩展、Win11 打包扩展：把 CLSID 加进当前用户的 `Shell Extensions\Blocked`
//! - Win11 默认经典菜单：当前用户下的 `{86ca1aa0-…}\InprocServer32`
//!
//! 每次写入都记下改之前的值，存进快照，所以任何改动都能精确撤销。

pub mod classic;
pub mod crash;
pub mod custom;
pub mod engine;
pub mod error;
pub mod history;
pub mod lang;
pub mod model;
pub mod names;
pub mod ops;
pub mod user;

#[cfg(windows)]
pub mod win;

pub use engine::{Engine, Platform};
pub use error::{Error, Result};

#[cfg(test)]
mod tests;
