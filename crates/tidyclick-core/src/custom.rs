//! 自己添加的菜单项：给文件、图片、文件夹、空白处或驱动器加一条“用某个程序打开”。
//!
//! 写在当前用户的注册表里（HKCU\Software\Classes\...\shell\Tidyclick.xxx），不用管理员权限，
//! 也不用重启资源管理器。键名以 Tidyclick. 开头，扫描时据此认出它们，可以删除。
//! 添加和删除都记成快照，和开关一样能撤销。

use std::collections::HashSet;

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::model::{KeyRef, Scene};
use crate::ops::{create_keys_ops, delete_tree_ops, Data, Hive, Op, Registry};

/// 键名前缀（小写比较）
pub const PREFIX: &str = "tidyclick.";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomSpec {
    /// 菜单上显示的文字
    pub name: String,
    /// 程序的完整路径
    pub program: String,
    /// 出现在哪些位置：文件、图片、文件夹、空白处、驱动器
    pub scenes: Vec<Scene>,
}

/// 每个位置的 shell 键，以及传给程序的参数（空白处用 %V：当前文件夹）
fn base(scene: Scene) -> Option<(&'static str, &'static str)> {
    match scene {
        Scene::File => Some((r"Software\Classes\*\shell", "%1")),
        Scene::Image => Some((r"Software\Classes\SystemFileAssociations\image\shell", "%1")),
        Scene::Folder => Some((r"Software\Classes\Directory\shell", "%1")),
        Scene::Background => Some((r"Software\Classes\Directory\Background\shell", "%V")),
        Scene::Drive => Some((r"Software\Classes\Drive\shell", "%1")),
        _ => None,
    }
}

/// 新菜单项的键名，用时间区分
pub fn key_name(now: u64) -> String {
    let mut n = now;
    let mut s = Vec::new();
    loop {
        s.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    s.reverse();
    format!("Tidyclick.{}", String::from_utf8_lossy(&s))
}

/// 检查并整理用户填的内容
pub fn normalize(spec: &CustomSpec) -> Result<CustomSpec> {
    let name = spec.name.trim().to_string();
    let program = spec.program.trim().trim_matches('"').trim().to_string();
    if name.is_empty() {
        return Err(Error::Unsupported("请填写菜单上显示的文字".into()));
    }
    if name.chars().count() > 80 {
        return Err(Error::Unsupported("菜单文字太长了，请控制在 80 个字以内".into()));
    }
    let absolute = program.len() > 3 && program.as_bytes()[1] == b':' && (program.as_bytes()[2] == b'\\' || program.as_bytes()[2] == b'/');
    if !absolute && !program.starts_with(r"\\") {
        return Err(Error::Unsupported("请选择程序的完整路径".into()));
    }
    let mut scenes: Vec<Scene> = Vec::new();
    for s in &spec.scenes {
        if base(*s).is_none() {
            return Err(Error::Unsupported("只能添加到文件、图片、文件夹、空白处或驱动器".into()));
        }
        if !scenes.contains(s) {
            scenes.push(*s);
        }
    }
    if scenes.is_empty() {
        return Err(Error::Unsupported("请至少选择一个位置".into()));
    }
    Ok(CustomSpec { name, program, scenes })
}

/// 新建菜单项要做的操作。spec 要先经过 normalize。
pub fn create_ops(reg: &dyn Registry, spec: &CustomSpec, key: &str) -> Result<Vec<Op>> {
    let mut ops = Vec::new();
    // 几个位置可能要新建同一个上级键（比如 Directory），只建一次，撤销时才能按顺序删干净
    let mut created = HashSet::new();
    for s in &spec.scenes {
        let Some((shell, arg)) = base(*s) else { continue };
        let path = format!(r"{shell}\{key}");
        let command = format!(r"{path}\command");
        if reg.key_exists(Hive::Hkcu, &path)? {
            return Err(Error::Unsupported("同名的菜单项已经存在，请稍后再试".into()));
        }
        for op in create_keys_ops(reg, Hive::Hkcu, &command, 2)? {
            if let Op::Key { path, .. } = &op {
                if !created.insert(path.to_lowercase()) {
                    continue;
                }
            }
            ops.push(op);
        }
        let value = |path: &str, name: &str, data: String| Op::Value { hive: Hive::Hkcu, path: path.to_string(), name: name.to_string(), before: None, after: Some(Data::Sz(data)) };
        ops.push(value(&path, "MUIVerb", spec.name.clone()));
        ops.push(value(&path, "Icon", format!("{},0", spec.program)));
        ops.push(value(&command, "", format!("\"{}\" \"{arg}\"", spec.program)));
    }
    Ok(ops)
}

/// 删除一个自己添加的菜单项（它在各个位置的键）
pub fn remove_ops(reg: &dyn Registry, keys: &[KeyRef]) -> Result<Vec<Op>> {
    let mut ops = Vec::new();
    for k in keys {
        let leaf = k.path.rsplit('\\').next().unwrap_or("").to_lowercase();
        if k.hive != Hive::Hkcu || !leaf.starts_with(PREFIX) {
            return Err(Error::Unsupported("只能删除在 Tidyclick 里添加的菜单项".into()));
        }
        ops.extend(delete_tree_ops(reg, k.hive, &k.path)?);
    }
    Ok(ops)
}
