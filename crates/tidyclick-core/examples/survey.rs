//! 在一台装了很多软件的 Windows 上，看 Tidyclick 把每个菜单项认成了谁、用了哪个图标。只读，不改注册表。
//!
//! `cargo run -p tidyclick-core --example survey` 打印一张表。
//! 加 `--check` 时再对照 EXPECTED：认错名字、拿错图标就以非零退出（见 .github/workflows/software.yml）。
//! 加 `--icons` 时把用到的图标按 data URL 打印出来，方便凑成一张图来看。

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only");
}

#[cfg(windows)]
fn main() {
    windows::main()
}

#[cfg(windows)]
mod windows {
    use std::collections::{BTreeMap, BTreeSet};

    use tidyclick_core::model::{ClassicRow, ItemKind, MenuItem, ScanResult};
    use tidyclick_core::names::{component_subject, readable_for};
    use tidyclick_core::win::fileinfo::{icon_data_url, version_info};
    use tidyclick_core::win::{menuprobe, WinPlatform, WinRegistry};

    /// 菜单组件路径里的一段（小写）、该认成的软件名、图标该来自哪个程序（空的只看有没有图标）。没装的跳过
    const EXPECTED: &[(&str, &str, &str)] = &[
        (r"\7-zip\7-zip.dll", "7-Zip", r"C:\Program Files\7-Zip\7zFM.exe"),
        (r"\bcshellex64.dll", "Beyond Compare", r"C:\Program Files\Beyond Compare 5\BCompare.exe"),
        (r"\kdiff3ext.dll", "KDiff3", r"C:\Program Files\KDiff3\bin\kdiff3.exe"),
        (r"\nppshell.dll", "Notepad++", r"C:\Program Files\Notepad++\notepad++.exe"),
        (r"\peazip.exe", "PeaZip", r"C:\Program Files\PeaZip\peazip.exe"),
        (r"\sublime_text.exe", "Sublime Text", r"C:\Program Files\Sublime Text\sublime_text.exe"),
        (r"\gvimext.dll", "Vim", ""),
        (r"\tortoisegitstub.dll", "TortoiseGit", ""),
        (r"\tortoisestub.dll", "TortoiseSVN", ""),
        (r"\winmergecontextmenu.dll", "WinMerge", r"C:\Program Files\WinMerge\WinMergeU.exe"),
        (r"\rarext.dll", "WinRAR", r"C:\Program Files\WinRAR\WinRAR.exe"),
        (r"\nanazip.shellextension.dll", "NanaZip", ""),
        (r"\dropboxext64", "Dropbox", r"C:\Program Files (x86)\Dropbox\Client\Dropbox.exe"),
        (r"\drivefsext.dll", "Google Drive", ""),
        (r"\lhshellext64.dll", "LockHunter", r"C:\Program Files\LockHunter\LockHunter.exe"),
        (r"\mbshlext.dll", "Malwarebytes", ""),
        (r"\nccontextmenu.dll", "Nextcloud", r"C:\Program Files\Nextcloud\nextcloud.exe"),
        (r"\powertoys.powerrenameext.dll", "PowerToys", r"C:\Program Files\PowerToys\PowerToys.exe"),
        (r"\teracopy\context.dll", "TeraCopy", ""),
        (r"\winscp.exe", "WinSCP", r"C:\Program Files (x86)\WinSCP\WinSCP.exe"),
        (r"\bdzshl.x64.dll", "Bandizip", r"C:\Program Files\Bandizip\Bandizip.exe"),
        (r"\bzshell.x64.dll", "Bandizip", r"C:\Program Files\Bandizip\Bandizip.exe"),
        (r"\qq_explorer_command.dll", "QQ", r"C:\Program Files\Tencent\QQNT\QQ.exe"),
        (r"\quarkshellext", "夸克", ""),
        (r"\thunder network\addins\shl_ext", "迅雷", ""),
        (r"\ybcontextmenu.dll", "Yuanbao", ""),
        (r"\yunshellcommand64.dll", "百度网盘", ""),
        (r"\yunshellextv164.dll", "百度网盘", ""),
        (r"\irfanviewshellext64.dll", "IrfanView", r"C:\Program Files\IrfanView\i_view64.exe"),
        (r"\contextmenushim64.dll", "Adobe Acrobat", r"C:\Program Files\Adobe\Acrobat DC\Acrobat\Acrobat.exe"),
        (r"\hardlinkshellext.dll", "Link Shell Extension", ""),
        (r"\filesyncshell64.dll", "Microsoft OneDrive", ""),
        (r"\pdf24-doctool.exe", "PDF24 Creator", ""),
        (r"\pixpincontextmenuext.dll", "PixPin", ""),
        (r"\potplayermini64.exe", "PotPlayer", r"C:\Program Files\DAUM\PotPlayer\PotPlayerMini64.exe"),
        (r"\sharex.exe", "ShareX", r"C:\Program Files\ShareX\ShareX.exe"),
        (r"\vlc.exe", "VLC media player", r"C:\Program Files\VideoLAN\VLC\vlc.exe"),
    ];

    /// 对任何软件都该成立的：名字读得懂，不是组件的说明或代号，也有图标
    fn trouble(scan: &ScanResult, i: &MenuItem) -> Option<&'static str> {
        let odd = |s: &str| s.trim().is_empty() || s.contains(char::is_control);
        if odd(&i.name) || odd(&i.source.name) {
            Some("unreadable name")
        } else if i.source.name.contains('_') {
            Some("a code name")
        } else if component_subject(&i.source.name).is_some() && i.source.name != "Link Shell Extension" {
            Some("named after the component, not the software")
        } else if i.kind == ItemKind::ShellEx && rows_of(scan, i).is_empty() && !readable_for(&i.name, &i.source.name) {
            Some("a name that does not say whose it is")
        } else if i.source.icon.is_none() {
            Some("no icon")
        } else {
            None
        }
    }

    fn hash(s: &str) -> String {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for b in s.bytes() {
            h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
        format!("{:08x}", (h >> 32) as u32)
    }

    fn rows_of<'a>(scan: &'a ScanResult, item: &'a MenuItem) -> Vec<&'a ClassicRow> {
        let own = item.menu_rows.values().flatten().filter(|r| !r.sep);
        let whole = scan.classic_rows.values().flatten().filter(|r| r.item.as_deref() == Some(item.id.as_str()));
        own.chain(whole).collect()
    }

    pub fn main() {
        if let Some(code) = menuprobe::run_from_args() {
            std::process::exit(code);
        }
        let args: Vec<String> = std::env::args().skip(1).collect();
        let platform = WinPlatform::new(None).with_menu_probe(std::env::current_exe().ok());
        let scan = tidyclick_core::engine::look(Box::new(WinRegistry), Box::new(platform)).expect("scan");

        let mut icons: BTreeMap<String, String> = BTreeMap::new();
        let mut short = |icon: &Option<String>| match icon {
            Some(i) => {
                let h = hash(i);
                icons.entry(h.clone()).or_insert_with(|| i.clone());
                h
            }
            None => "-".into(),
        };
        println!("kind | name | raw name | software | publisher | own icon | software icon | in the menu | file");
        let third: Vec<&MenuItem> = scan.items.iter().filter(|i| !i.source.system).collect();
        for i in &third {
            let rows = rows_of(&scan, i);
            let labels: BTreeSet<String> = rows.iter().map(|r| format!("{}[{}]", r.label, if r.drawn { "drawn".into() } else { short(&r.icon) })).collect();
            println!(
                "ITEM {:?} | {} | {} | {} | {} | {} | {} | {} | {}",
                i.kind,
                i.name,
                i.raw_name.as_deref().unwrap_or("-"),
                i.source.name,
                i.source.publisher,
                short(&i.icon),
                short(&i.source.icon),
                labels.into_iter().take(4).collect::<Vec<_>>().join(" ; "),
                i.file.as_deref().unwrap_or("-")
            );
        }
        let files: BTreeSet<&str> = third.iter().filter_map(|i| i.file.as_deref()).collect();
        for f in &files {
            let v = version_info(f).unwrap_or_default();
            println!("FILE {f} | {} | {} | {}", v.company, v.product, v.description);
        }
        if args.iter().any(|a| a == "--icons") {
            for (h, url) in &icons {
                println!("ICON {h} {url}");
            }
        }
        if args.iter().any(|a| a == "--check") {
            let mut wrong = 0;
            for i in &third {
                if let Some(why) = trouble(&scan, i) {
                    println!("FAIL {:?} by {:?}: {why}", i.name, i.source.name);
                    wrong += 1;
                }
            }
            for (path, name, exe) in EXPECTED {
                let found: Vec<&&MenuItem> = third.iter().filter(|i| i.file.as_deref().is_some_and(|f| f.to_lowercase().contains(path))).collect();
                if found.is_empty() {
                    println!("SKIP {name}: not installed");
                    continue;
                }
                let icon = if exe.is_empty() { None } else { icon_data_url(exe, 0) };
                for i in found {
                    let same = exe.is_empty() || (icon.is_some() && i.source.icon == icon);
                    let ok = i.source.name == *name && same;
                    println!("{} {name}: {:?} found as {:?}, icon {}", if ok { "OK  " } else { "FAIL" }, i.name, i.source.name, if same { "matches" } else { "differs" });
                    wrong += usize::from(!ok);
                }
            }
            if wrong > 0 {
                std::process::exit(1);
            }
        }
    }
}
