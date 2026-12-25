//! 普通账户在提权框里输入另一个管理员账户的密码时，程序会以那个管理员账户运行，
//! “当前用户”的注册表和 AppData 都成了管理员的。要改的仍然应当是桌面上登录的那个人的菜单。
//! Windows 部分见 win::user；这里是和平台无关、可以单独测试的部分。

/// 以管理员身份重新打开自己时，用这个参数把原来那个人的 SID 带过去
pub const FOR_USER: &str = "--for-user=";

/// 从命令行参数里取出 --for-user=，格式不对的不要
pub fn for_user_arg<I: IntoIterator<Item = String>>(args: I) -> Option<String> {
    args.into_iter().find_map(|a| a.strip_prefix(FOR_USER).map(str::to_string)).filter(|s| valid_user_sid(s))
}

/// 内存里的 SID（版本、子权限个数、6 字节标识权限、若干 4 字节子权限）转成 S-1-5-21-… 的写法
pub fn sid_to_string(b: &[u8]) -> Option<String> {
    let (&revision, rest) = b.split_first()?;
    let (&count, rest) = rest.split_first()?;
    let count = count as usize;
    if revision != 1 || count > 15 || rest.len() < 6 + 4 * count {
        return None;
    }
    let authority = rest[..6].iter().fold(0u64, |a, &x| (a << 8) | u64::from(x));
    let mut s = if authority >> 32 == 0 { format!("S-1-{authority}") } else { format!("S-1-0x{authority:012X}") };
    for sub in rest[6..6 + 4 * count].as_chunks::<4>().0 {
        s.push_str(&format!("-{}", u32::from_le_bytes(*sub)));
    }
    Some(s)
}

/// 只认 S-1-数字-数字…：它要拼进注册表路径，不能混进别的字符
pub fn valid_user_sid(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("S-1-") else { return false };
    let parts: Vec<&str> = rest.split('-').collect();
    (2..=16).contains(&parts.len()) && parts.iter().all(|p| !p.is_empty() && p.len() <= 10 && p.bytes().all(|c| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sids_are_written_like_windows_does() {
        // S-1-5-18（SYSTEM）
        assert_eq!(sid_to_string(&[1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0]).as_deref(), Some("S-1-5-18"));
        // S-1-5-21-1-2-3-1001
        let mut b = vec![1, 5, 0, 0, 0, 0, 0, 5];
        for n in [21u32, 1, 2, 3, 1001] {
            b.extend(n.to_le_bytes());
        }
        assert_eq!(sid_to_string(&b).as_deref(), Some("S-1-5-21-1-2-3-1001"));
        // 长度不够、版本不对
        assert_eq!(sid_to_string(&b[..b.len() - 1]), None);
        assert_eq!(sid_to_string(&[2, 0, 0, 0, 0, 0, 0, 5]), None);
        assert_eq!(sid_to_string(&[]), None);
    }

    #[test]
    fn only_plain_sids_are_accepted() {
        assert!(valid_user_sid("S-1-5-21-3623811015-3361044348-30300820-1013"));
        assert!(!valid_user_sid("S-1-5"));
        assert!(!valid_user_sid(r"S-1-5-21-1\..\Software"));
        assert!(!valid_user_sid("S-1-5-21--1"));
        assert!(!valid_user_sid("s-1-5-21-1"));
        assert!(!valid_user_sid(""));
    }

    #[test]
    fn the_original_user_comes_from_the_command_line() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(for_user_arg(args(&["tidyclick.exe", "--for-user=S-1-5-21-1-2-3-1001"])).as_deref(), Some("S-1-5-21-1-2-3-1001"));
        assert_eq!(for_user_arg(args(&["tidyclick.exe", "--for-user=HKLM"])), None);
        assert_eq!(for_user_arg(args(&["tidyclick.exe"])), None);
    }
}
