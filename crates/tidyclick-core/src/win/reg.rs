//! 真实注册表。一律用 64 位视图，和 64 位资源管理器看到的一致。
//! “发送到”菜单的项是文件，它们的隐藏属性也从这里读写。

use std::borrow::Cow;
use std::io;
use std::os::windows::fs::MetadataExt;

use windows::core::HSTRING;
use windows::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_FLAGS_AND_ATTRIBUTES};

use winreg::enums::*;
use winreg::{RegKey, RegValue};

use crate::error::{Error, Result};
use crate::ops::{Data, Hive, Registry};

const READ: u32 = KEY_READ | KEY_WOW64_64KEY;
const WRITE: u32 = KEY_READ | KEY_WRITE | KEY_WOW64_64KEY;

pub fn root(h: Hive) -> RegKey {
    match h {
        Hive::Hklm => RegKey::predef(HKEY_LOCAL_MACHINE),
        Hive::Hkcu => match super::user::sid() {
            None => RegKey::predef(HKEY_CURRENT_USER),
            // 以别的账户的管理员身份运行：“当前用户”是桌面上登录的那个人（见 user.rs）。
            // 打不开（比如他已经注销）就退回 HKEY_USERS 本身：下面没有这些路径，也建不了键，
            // 读写都会失败，而不会悄悄改到管理员账户上
            Some(sid) => RegKey::predef(HKEY_USERS).open_subkey_with_flags(sid, WRITE).unwrap_or_else(|_| RegKey::predef(HKEY_USERS)),
        },
    }
}

pub fn open(h: Hive, path: &str) -> Option<RegKey> {
    root(h).open_subkey_with_flags(path, READ).ok()
}

pub fn get_str(k: &RegKey, name: &str) -> Option<String> {
    k.get_value::<String, _>(name).ok().map(|s| s.trim_end_matches('\0').to_string())
}

pub fn has_value(k: &RegKey, name: &str) -> bool {
    k.get_raw_value(name).is_ok()
}

fn not_found(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::NotFound
}

fn to_data(v: RegValue) -> Data {
    match v.vtype {
        REG_SZ => Data::Sz(utf16(&v.bytes)),
        REG_EXPAND_SZ => Data::ExpandSz(utf16(&v.bytes)),
        REG_DWORD if v.bytes.len() >= 4 => Data::Dword(u32::from_le_bytes([v.bytes[0], v.bytes[1], v.bytes[2], v.bytes[3]])),
        t => Data::Raw { vtype: t as u32, bytes: v.bytes.into_owned() },
    }
}

fn utf16(bytes: &[u8]) -> String {
    let words: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect();
    String::from_utf16_lossy(&words).trim_end_matches('\0').to_string()
}

fn sz_bytes(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(std::iter::once(0)).flat_map(|w| w.to_le_bytes()).collect()
}

fn reg_type(t: u32) -> RegType {
    match t {
        0 => REG_NONE,
        1 => REG_SZ,
        2 => REG_EXPAND_SZ,
        4 => REG_DWORD,
        5 => REG_DWORD_BIG_ENDIAN,
        7 => REG_MULTI_SZ,
        11 => REG_QWORD,
        _ => REG_BINARY,
    }
}

fn to_raw(d: &Data) -> RegValue<'static> {
    match d {
        Data::Sz(s) => RegValue { bytes: Cow::Owned(sz_bytes(s)), vtype: REG_SZ },
        Data::ExpandSz(s) => RegValue { bytes: Cow::Owned(sz_bytes(s)), vtype: REG_EXPAND_SZ },
        Data::Dword(n) => RegValue { bytes: Cow::Owned(n.to_le_bytes().to_vec()), vtype: REG_DWORD },
        Data::Raw { vtype, bytes } => RegValue { bytes: Cow::Owned(bytes.clone()), vtype: reg_type(*vtype) },
    }
}

fn split(path: &str) -> (&str, &str) {
    match path.rfind('\\') {
        Some(i) => (&path[..i], &path[i + 1..]),
        None => ("", path),
    }
}

pub struct WinRegistry;

impl Registry for WinRegistry {
    fn get(&self, hive: Hive, path: &str, name: &str) -> Result<Option<Data>> {
        let Some(k) = open(hive, path) else { return Ok(None) };
        match k.get_raw_value(name) {
            Ok(v) => Ok(Some(to_data(v))),
            Err(e) if not_found(&e) => Ok(None),
            Err(e) => Err(Error::from_reg(e, path)),
        }
    }

    fn set(&self, hive: Hive, path: &str, name: &str, data: &Data) -> Result<()> {
        let (k, _) = root(hive).create_subkey_with_flags(path, WRITE).map_err(|e| Error::from_reg(e, path))?;
        k.set_raw_value(name, &to_raw(data)).map_err(|e| Error::from_reg(e, path))
    }

    fn delete_value(&self, hive: Hive, path: &str, name: &str) -> Result<()> {
        let k = match root(hive).open_subkey_with_flags(path, WRITE) {
            Ok(k) => k,
            Err(e) if not_found(&e) => return Ok(()),
            Err(e) => return Err(Error::from_reg(e, path)),
        };
        match k.delete_value(name) {
            Ok(()) => Ok(()),
            Err(e) if not_found(&e) => Ok(()),
            Err(e) => Err(Error::from_reg(e, path)),
        }
    }

    fn key_exists(&self, hive: Hive, path: &str) -> Result<bool> {
        Ok(open(hive, path).is_some())
    }

    fn create_key(&self, hive: Hive, path: &str) -> Result<()> {
        root(hive).create_subkey_with_flags(path, WRITE).map(|_| ()).map_err(|e| Error::from_reg(e, path))
    }

    fn delete_key(&self, hive: Hive, path: &str) -> Result<()> {
        let (parent, leaf) = split(path);
        let p = match root(hive).open_subkey_with_flags(parent, WRITE) {
            Ok(k) => k,
            Err(e) if not_found(&e) => return Ok(()),
            Err(e) => return Err(Error::from_reg(e, path)),
        };
        match p.delete_subkey_with_flags(leaf, KEY_WOW64_64KEY) {
            Ok(()) => Ok(()),
            Err(e) if not_found(&e) => Ok(()),
            Err(e) => Err(Error::from_reg(e, path)),
        }
    }

    fn values(&self, hive: Hive, path: &str) -> Result<Vec<(String, Data)>> {
        let Some(k) = open(hive, path) else { return Ok(vec![]) };
        Ok(k.enum_values().flatten().map(|(n, v)| (n, to_data(v))).collect())
    }

    fn subkeys(&self, hive: Hive, path: &str) -> Result<Vec<String>> {
        let Some(k) = open(hive, path) else { return Ok(vec![]) };
        Ok(k.enum_keys().flatten().collect())
    }

    fn file_hidden(&self, path: &str) -> Result<Option<bool>> {
        match std::fs::symlink_metadata(path) {
            Ok(m) => Ok(Some(m.file_attributes() & ATTR_HIDDEN != 0)),
            Err(e) if not_found(&e) => Ok(None),
            Err(e) => Err(Error::Io(format!("{path}：{e}"))),
        }
    }

    fn set_file_hidden(&self, path: &str, hidden: bool) -> Result<()> {
        let attrs = std::fs::symlink_metadata(path).map_err(|e| Error::Io(format!("{path}：{e}")))?.file_attributes();
        // NORMAL 只能单独出现，和别的属性一起设会失败
        let mut a = attrs & !ATTR_NORMAL;
        if hidden {
            a |= ATTR_HIDDEN;
        } else {
            a &= !ATTR_HIDDEN;
        }
        if a == 0 {
            a = ATTR_NORMAL;
        }
        unsafe { SetFileAttributesW(&HSTRING::from(path), FILE_FLAGS_AND_ATTRIBUTES(a)) }.map_err(|e| Error::Io(format!("{path}：{}", e.message())))
    }
}

const ATTR_HIDDEN: u32 = 0x2;
const ATTR_NORMAL: u32 = 0x80;
