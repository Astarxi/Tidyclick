//! 改动的最小单位。每个 Op 同时记下改之前和改之后的值，所以任何改动都能精确撤销。
//! 绝大多数是注册表；“发送到”菜单里的项是文件，开关的是文件的隐藏属性。

use serde::{Deserialize, Serialize};

use crate::error::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Hive {
    Hkcu,
    Hklm,
}

impl Hive {
    pub fn full_name(self) -> &'static str {
        match self {
            Hive::Hkcu => "HKEY_CURRENT_USER",
            Hive::Hklm => "HKEY_LOCAL_MACHINE",
        }
    }
}

/// 注册表值
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum Data {
    Sz(String),
    ExpandSz(String),
    Dword(u32),
    /// 其他类型原样保存，撤销时原样写回
    Raw { vtype: u32, bytes: Vec<u8> },
}

impl Data {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Data::Sz(s) | Data::ExpandSz(s) => Some(s),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Op {
    /// 把一个值从 before 改成 after。None 表示不存在。名字为空字符串表示默认值。
    Value {
        hive: Hive,
        path: String,
        name: String,
        before: Option<Data>,
        after: Option<Data>,
    },
    /// 新建或删除一个空键（不递归）。要删的键里还有东西时不删
    Key { hive: Hive, path: String, before: bool, after: bool },
    /// 文件的隐藏属性（“发送到”菜单不列出隐藏的文件）
    Hidden { path: String, before: bool, after: bool },
}

impl Op {
    pub fn inverse(&self) -> Op {
        match self.clone() {
            Op::Value { hive, path, name, before, after } => Op::Value { hive, path, name, before: after, after: before },
            Op::Key { hive, path, before, after } => Op::Key { hive, path, before: after, after: before },
            Op::Hidden { path, before, after } => Op::Hidden { path, before: after, after: before },
        }
    }

    pub fn needs_admin(&self) -> bool {
        match self {
            Op::Value { hive, .. } | Op::Key { hive, .. } => *hive == Hive::Hklm,
            // “发送到”文件夹在用户自己的目录里
            Op::Hidden { .. } => false,
        }
    }

    fn run(&self, reg: &dyn Registry) -> Result<()> {
        match self {
            Op::Value { hive, path, name, after, .. } => match after {
                Some(d) => reg.set(*hive, path, name, d),
                None => reg.delete_value(*hive, path, name),
            },
            Op::Key { hive, path, after, .. } => {
                if *after {
                    reg.create_key(*hive, path)
                } else if !reg.subkeys(*hive, path)?.is_empty() || !reg.values(*hive, path)?.is_empty() {
                    // 别的改动或别的程序还在用这个键，就留着它。比如两项一起关掉时共同建的上级键，只撤销其中一项
                    Ok(())
                } else {
                    reg.delete_key(*hive, path)
                }
            }
            Op::Hidden { path, after, .. } => reg.set_file_hidden(path, *after),
        }
    }
}

/// 只做我们需要的几件事，方便在测试里用内存实现替换
pub trait Registry {
    fn get(&self, hive: Hive, path: &str, name: &str) -> Result<Option<Data>>;
    /// 键不存在时自动创建
    fn set(&self, hive: Hive, path: &str, name: &str, data: &Data) -> Result<()>;
    /// 值不存在也算成功
    fn delete_value(&self, hive: Hive, path: &str, name: &str) -> Result<()>;
    fn key_exists(&self, hive: Hive, path: &str) -> Result<bool>;
    fn create_key(&self, hive: Hive, path: &str) -> Result<()>;
    /// 只删空键；键不存在也算成功
    fn delete_key(&self, hive: Hive, path: &str) -> Result<()>;
    fn values(&self, hive: Hive, path: &str) -> Result<Vec<(String, Data)>>;
    fn subkeys(&self, hive: Hive, path: &str) -> Result<Vec<String>>;
    /// 文件是不是隐藏的；文件不存在时返回 None
    fn file_hidden(&self, path: &str) -> Result<Option<bool>>;
    fn set_file_hidden(&self, path: &str, hidden: bool) -> Result<()>;
}

/// 依次执行；中途失败就把已经执行的退回去，保证要么全做要么全不做
pub fn apply_ops(reg: &dyn Registry, ops: &[Op]) -> Result<()> {
    for (i, op) in ops.iter().enumerate() {
        if let Err(e) = op.run(reg) {
            for done in ops[..i].iter().rev() {
                let _ = done.inverse().run(reg);
            }
            return Err(e);
        }
    }
    Ok(())
}

/// 撤销：倒序执行每一步的反操作
pub fn revert_ops(reg: &dyn Registry, ops: &[Op]) -> Result<()> {
    apply_ops(reg, &inverse_all(ops))
}

pub fn inverse_all(ops: &[Op]) -> Vec<Op> {
    ops.iter().rev().map(Op::inverse).collect()
}

/// 删除一个键（连同它的值和子键）对应的一串可撤销操作：先删值，再从最深处删键
pub fn delete_tree_ops(reg: &dyn Registry, hive: Hive, path: &str) -> Result<Vec<Op>> {
    let mut ops = Vec::new();
    if !reg.key_exists(hive, path)? {
        return Ok(ops);
    }
    for sub in reg.subkeys(hive, path)? {
        ops.extend(delete_tree_ops(reg, hive, &format!("{path}\\{sub}"))?);
    }
    for (name, data) in reg.values(hive, path)? {
        ops.push(Op::Value { hive, path: path.into(), name, before: Some(data), after: None });
    }
    ops.push(Op::Key { hive, path: path.into(), before: true, after: false });
    Ok(ops)
}

/// 把一个键（连同值和子键）挪到同一个 hive 里的另一处：先在新位置建好、写入值，再删掉旧的。
/// 调用前要确认新位置还不存在。
pub fn move_tree_ops(reg: &dyn Registry, hive: Hive, from: &str, to: &str) -> Result<Vec<Op>> {
    let mut ops = create_keys_ops(reg, hive, to, 1)?;
    copy_tree_ops(reg, hive, from, to, &mut ops)?;
    ops.extend(delete_tree_ops(reg, hive, from)?);
    Ok(ops)
}

fn copy_tree_ops(reg: &dyn Registry, hive: Hive, from: &str, to: &str, ops: &mut Vec<Op>) -> Result<()> {
    for (name, data) in reg.values(hive, from)? {
        ops.push(Op::Value { hive, path: to.into(), name, before: None, after: Some(data) });
    }
    for sub in reg.subkeys(hive, from)? {
        let dest = format!("{to}\\{sub}");
        ops.push(Op::Key { hive, path: dest.clone(), before: false, after: true });
        copy_tree_ops(reg, hive, &format!("{from}\\{sub}"), &dest, ops)?;
    }
    Ok(())
}

/// 确保一串键存在（从外到内），返回需要新建的那些
pub fn create_keys_ops(reg: &dyn Registry, hive: Hive, path: &str, from_depth: usize) -> Result<Vec<Op>> {
    let parts: Vec<&str> = path.split('\\').collect();
    let mut ops = Vec::new();
    for n in from_depth.max(1)..=parts.len() {
        let p = parts[..n].join("\\");
        if !reg.key_exists(hive, &p)? {
            ops.push(Op::Key { hive, path: p, before: false, after: true });
        }
    }
    Ok(ops)
}

// ------------------------------------------------------------------------------------------
// 内存实现：单元测试用，也用来在非 Windows 系统上跑通流程
// ------------------------------------------------------------------------------------------

use std::cell::RefCell;
use std::collections::BTreeMap;

type MemKeys = BTreeMap<(Hive, String), BTreeMap<String, (String, Data)>>;

#[derive(Default, Debug)]
pub struct MemRegistry {
    keys: RefCell<MemKeys>,
    /// 文件路径（小写）→ 是否隐藏
    files: RefCell<BTreeMap<String, bool>>,
    /// 设为 true 时，所有 HKLM 写入都返回“需要管理员权限”
    pub deny_hklm: std::cell::Cell<bool>,
}

fn norm(p: &str) -> String {
    p.trim_matches('\\').to_lowercase()
}

impl MemRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// 测试用：放一个文件
    pub fn add_file(&self, path: &str, hidden: bool) {
        self.files.borrow_mut().insert(path.to_lowercase(), hidden);
    }

    fn check(&self, hive: Hive) -> Result<()> {
        if hive == Hive::Hklm && self.deny_hklm.get() {
            return Err(crate::error::Error::NeedsElevation);
        }
        Ok(())
    }

    fn ensure(&self, hive: Hive, path: &str) {
        let parts: Vec<&str> = path.trim_matches('\\').split('\\').collect();
        let mut keys = self.keys.borrow_mut();
        for n in 1..=parts.len() {
            keys.entry((hive, norm(&parts[..n].join("\\")))).or_default();
        }
    }
}

impl Registry for MemRegistry {
    fn get(&self, hive: Hive, path: &str, name: &str) -> Result<Option<Data>> {
        Ok(self.keys.borrow().get(&(hive, norm(path))).and_then(|k| k.get(&name.to_lowercase())).map(|(_, d)| d.clone()))
    }
    fn set(&self, hive: Hive, path: &str, name: &str, data: &Data) -> Result<()> {
        self.check(hive)?;
        self.ensure(hive, path);
        self.keys.borrow_mut().get_mut(&(hive, norm(path))).unwrap().insert(name.to_lowercase(), (name.to_string(), data.clone()));
        Ok(())
    }
    fn delete_value(&self, hive: Hive, path: &str, name: &str) -> Result<()> {
        self.check(hive)?;
        if let Some(k) = self.keys.borrow_mut().get_mut(&(hive, norm(path))) {
            k.remove(&name.to_lowercase());
        }
        Ok(())
    }
    fn key_exists(&self, hive: Hive, path: &str) -> Result<bool> {
        Ok(self.keys.borrow().contains_key(&(hive, norm(path))))
    }
    fn create_key(&self, hive: Hive, path: &str) -> Result<()> {
        self.check(hive)?;
        self.ensure(hive, path);
        Ok(())
    }
    fn delete_key(&self, hive: Hive, path: &str) -> Result<()> {
        self.check(hive)?;
        if !self.subkeys(hive, path)?.is_empty() {
            return Err(crate::error::Error::Registry(format!("{path} 下还有子键")));
        }
        self.keys.borrow_mut().remove(&(hive, norm(path)));
        Ok(())
    }
    fn values(&self, hive: Hive, path: &str) -> Result<Vec<(String, Data)>> {
        Ok(self.keys.borrow().get(&(hive, norm(path))).map(|k| k.values().cloned().collect()).unwrap_or_default())
    }
    fn subkeys(&self, hive: Hive, path: &str) -> Result<Vec<String>> {
        let prefix = format!("{}\\", norm(path));
        Ok(self
            .keys
            .borrow()
            .keys()
            .filter(|(h, p)| *h == hive && p.starts_with(&prefix) && !p[prefix.len()..].contains('\\'))
            .map(|(_, p)| p[prefix.len()..].to_string())
            .collect())
    }
    fn file_hidden(&self, path: &str) -> Result<Option<bool>> {
        Ok(self.files.borrow().get(&path.to_lowercase()).copied())
    }
    fn set_file_hidden(&self, path: &str, hidden: bool) -> Result<()> {
        match self.files.borrow_mut().get_mut(&path.to_lowercase()) {
            Some(h) => {
                *h = hidden;
                Ok(())
            }
            None => Err(crate::error::Error::NotFound(format!("{path} 不存在"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_and_revert_roundtrip() {
        let reg = MemRegistry::new();
        reg.set(Hive::Hkcu, "A\\B", "x", &Data::Sz("1".into())).unwrap();
        let ops = vec![
            Op::Value { hive: Hive::Hkcu, path: "A\\B".into(), name: "x".into(), before: Some(Data::Sz("1".into())), after: None },
            Op::Value { hive: Hive::Hkcu, path: "A\\B".into(), name: "y".into(), before: None, after: Some(Data::Dword(2)) },
        ];
        apply_ops(&reg, &ops).unwrap();
        assert_eq!(reg.get(Hive::Hkcu, "A\\B", "x").unwrap(), None);
        assert_eq!(reg.get(Hive::Hkcu, "A\\B", "y").unwrap(), Some(Data::Dword(2)));
        revert_ops(&reg, &ops).unwrap();
        assert_eq!(reg.get(Hive::Hkcu, "A\\B", "x").unwrap(), Some(Data::Sz("1".into())));
        assert_eq!(reg.get(Hive::Hkcu, "A\\B", "y").unwrap(), None);
    }

    #[test]
    fn failed_apply_rolls_back() {
        let reg = MemRegistry::new();
        reg.deny_hklm.set(true);
        let ops = vec![
            Op::Value { hive: Hive::Hkcu, path: "K".into(), name: "a".into(), before: None, after: Some(Data::Sz("".into())) },
            Op::Value { hive: Hive::Hklm, path: "K".into(), name: "b".into(), before: None, after: Some(Data::Sz("".into())) },
        ];
        assert!(apply_ops(&reg, &ops).is_err());
        assert_eq!(reg.get(Hive::Hkcu, "K", "a").unwrap(), None);
    }

    #[test]
    fn move_tree_is_reversible() {
        let reg = MemRegistry::new();
        reg.set(Hive::Hklm, r"C\.txt\ShellNew", "NullFile", &Data::Sz("".into())).unwrap();
        reg.set(Hive::Hklm, r"C\.txt\ShellNew\Config", "x", &Data::Dword(1)).unwrap();
        let ops = move_tree_ops(&reg, Hive::Hklm, r"C\.txt\ShellNew", r"C\.txt\-ShellNew").unwrap();
        apply_ops(&reg, &ops).unwrap();
        assert!(!reg.key_exists(Hive::Hklm, r"C\.txt\ShellNew").unwrap());
        assert_eq!(reg.get(Hive::Hklm, r"C\.txt\-ShellNew", "NullFile").unwrap(), Some(Data::Sz("".into())));
        assert_eq!(reg.get(Hive::Hklm, r"C\.txt\-ShellNew\Config", "x").unwrap(), Some(Data::Dword(1)));
        revert_ops(&reg, &ops).unwrap();
        assert!(!reg.key_exists(Hive::Hklm, r"C\.txt\-ShellNew").unwrap());
        assert_eq!(reg.get(Hive::Hklm, r"C\.txt\ShellNew\Config", "x").unwrap(), Some(Data::Dword(1)));
    }

    #[test]
    fn hidden_file_roundtrip() {
        let reg = MemRegistry::new();
        reg.add_file(r"C:\SendTo\Mail.MAPIMail", false);
        let ops = vec![Op::Hidden { path: r"C:\SendTo\Mail.MAPIMail".into(), before: false, after: true }];
        apply_ops(&reg, &ops).unwrap();
        assert_eq!(reg.file_hidden(r"c:\sendto\mail.mapimail").unwrap(), Some(true));
        revert_ops(&reg, &ops).unwrap();
        assert_eq!(reg.file_hidden(r"C:\SendTo\Mail.MAPIMail").unwrap(), Some(false));
        assert!(!ops[0].needs_admin());
    }

    #[test]
    fn delete_tree_is_reversible() {
        let reg = MemRegistry::new();
        reg.set(Hive::Hkcu, "C\\{x}\\Inproc", "", &Data::Sz("".into())).unwrap();
        let ops = delete_tree_ops(&reg, Hive::Hkcu, "C\\{x}").unwrap();
        apply_ops(&reg, &ops).unwrap();
        assert!(!reg.key_exists(Hive::Hkcu, "C\\{x}").unwrap());
        revert_ops(&reg, &ops).unwrap();
        assert_eq!(reg.get(Hive::Hkcu, "C\\{x}\\Inproc", "").unwrap(), Some(Data::Sz("".into())));
    }
}
