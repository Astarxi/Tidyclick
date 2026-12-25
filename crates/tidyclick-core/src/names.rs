//! 软件自己写在文件里的名字的整理，和平台无关，方便测试。

use std::collections::HashMap;

/// 开发模板里没改掉的占位文字，比如 “TODO: <Company name>”“Your Company”。
/// 这种当作没写，改用别的来源（数字签名、文件名）。
pub fn is_placeholder(s: &str) -> bool {
    let t = s.trim().to_lowercase();
    if t.is_empty() || !t.chars().any(char::is_alphanumeric) {
        return true;
    }
    // “TODO: …”“FIXME …”，但不误伤 Todoist 这种名字
    let marker = |word: &str| t.strip_prefix(word).is_some_and(|rest| !rest.starts_with(char::is_alphanumeric));
    if marker("todo") || marker("fixme") || (t.contains('<') && t.contains('>')) {
        return true;
    }
    const TEMPLATES: [&str; 12] = [
        "company name",
        "companyname",
        "your company",
        "your company name",
        "yourcompany",
        "my company",
        "mycompany",
        "default company name",
        "product name",
        "productname",
        "unknown",
        "n/a",
    ];
    TEMPLATES.contains(&t.as_str())
}

/// 像版本号的名字：“2.17.10”“v1.2”。装在版本号文件夹里的文件，要再往上找一层才是软件的文件夹
pub fn is_version(s: &str) -> bool {
    let t = s.trim().trim_start_matches(['v', 'V']);
    !t.is_empty() && t.chars().any(|c| c.is_ascii_digit()) && t.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// 文件所在的文件夹
pub fn parent_dir(path: &str) -> Option<&str> {
    path.trim_end_matches(['\\', '/']).rsplit_once(['\\', '/']).map(|(d, _)| d).filter(|d| !d.is_empty())
}

/// 文件夹路径里最靠里、又不是版本号的那一层名字：…\doubao_ext\2.17.10 → doubao_ext
pub fn meaningful_leaf(dir: &str) -> Option<&str> {
    dir.split(['\\', '/']).rev().find(|p| !p.is_empty() && !p.ends_with(':') && !is_version(p))
}

/// 这些文件夹名说明不了是哪个软件
const GENERIC: &[&str] = &[
    "bin", "x64", "x86", "amd64", "arm64", "lib", "libs", "ext", "exts", "shell", "shellext", "shellex", "plugin", "plugins", "addin", "addins",
    "common", "commonfiles", "programs", "program", "files", "programfiles", "programfilesx86", "programdata", "appdata", "local", "roaming",
    "temp", "tmp", "users", "app", "apps", "tools", "uninstall", "uninst", "resources", "res", "data", "current", "windows", "system32",
];

fn squash(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// 文件夹名拆成可以拿来比较的词：“doubao_ext” → doubao、doubaoext；“Quark” → quark。去掉纯数字和泛泛的词
pub fn folder_words(name: &str) -> Vec<String> {
    let lower = name.to_lowercase();
    let mut words: Vec<String> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !w.chars().all(|c| c.is_ascii_digit()) && !GENERIC.contains(w))
        .map(str::to_string)
        .collect();
    let whole = squash(name);
    if !whole.is_empty() && !GENERIC.contains(&whole.as_str()) && !words.contains(&whole) {
        words.push(whole);
    }
    words
}

/// 软件安装文件夹名用来比较的形式；泛泛的名字（bin、Common）和太短的不算
pub fn app_key(leaf: &str) -> Option<String> {
    let k = squash(leaf);
    (k.chars().count() >= 2 && !k.chars().all(|c| c.is_ascii_digit()) && !GENERIC.contains(&k.as_str())).then_some(k)
}

/// “已安装的应用”里的名字去掉结尾的版本号和位数：“7-Zip 24.09 (x64)” → “7-Zip”
pub fn clean_app_name(name: &str) -> String {
    let mut words: Vec<&str> = name.split_whitespace().collect();
    // “IrfanView 64-bit for Win7, Win8, Win10, Win11”“Git for Windows”：后面说的是给哪些系统用的
    let system = |w: &&str| {
        let w = w.trim_matches([',', '/', '(', ')']).to_lowercase();
        w == "and" || w.strip_prefix("windows").or_else(|| w.strip_prefix("win")).unwrap_or(&w).chars().all(|c| c.is_ascii_digit() || c == '.')
    };
    if let Some(at) = words.iter().position(|w| w.eq_ignore_ascii_case("for")).filter(|&at| at > 0 && at + 1 < words.len() && words[at + 1..].iter().all(system)) {
        words.truncate(at);
    }
    while words.len() > 1 {
        let whole = words[words.len() - 1];
        let last = whole.trim_matches(['(', ')']).to_lowercase();
        let note = whole.starts_with('(') && ["user", "preview"].contains(&last.as_str());
        // Inno Setup 登记的名字是“PixPin 版本 3.7.4.8”“Git version 2.51”
        if note || is_version(&last) || ["x64", "x86", "64-bit", "32-bit", "64位", "32位", "版本", "version"].contains(&last.as_str()) {
            words.pop();
        } else {
            break;
        }
    }
    words.join(" ")
}

/// 文件名去掉结尾的时间戳或版本号：“quarkshellext_20261211103435” → “quarkshellext”
pub fn clean_stem(stem: &str) -> &str {
    match stem.rsplit_once(['_', '-', ' ']) {
        Some((head, tail)) if !head.is_empty() && ((tail.len() >= 6 && tail.chars().all(|c| c.is_ascii_digit())) || (tail.contains('.') && is_version(tail))) => head,
        _ => stem,
    }
}

/// 安装向导模板留下的产品名：“BaiduYunGuanjia Application” → “BaiduYunGuanjia”。不是这种就给 None
pub fn template_product(name: &str) -> Option<&str> {
    let cut = name.len().checked_sub(" application".len())?;
    let (head, tail) = (name.get(..cut)?.trim(), name.get(cut..)?);
    (tail.eq_ignore_ascii_case(" application") && !head.is_empty()).then_some(head)
}

/// 菜单组件旁边的一个程序（.exe）和它写的版本信息
#[derive(Clone, Debug, Default)]
pub struct Program {
    pub path: String,
    pub product: String,
    pub company: String,
}

impl Program {
    /// 主程序一般以产品名命名：Bandizip.exe、QQ.exe、Everything64.exe
    pub fn named_after(&self, product: &str) -> bool {
        let Some(stem) = file_stem(&self.path) else {
            return false;
        };
        let same = |name: &str| {
            let key = squash(name);
            !key.is_empty() && (squash(stem) == key || squash(without_arch(stem)) == key)
        };
        // 产品名前面带公司名的：Microsoft OneDrive 的主程序是 OneDrive.exe
        let short = product.split_once(' ').filter(|(maker, _)| self.company.to_lowercase().starts_with(&maker.to_lowercase())).map(|(_, rest)| rest);
        same(product) || short.is_some_and(same)
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

fn file_stem(path: &str) -> Option<&str> {
    let name = file_name(path);
    Some(name.rsplit_once('.').map_or(name, |(s, _)| s)).filter(|s| !s.is_empty())
}

/// 文件名去掉结尾的位数：“Everything64” → “Everything”，“Arkview.x64” → “Arkview”
fn without_arch(stem: &str) -> &str {
    let lower = stem.to_ascii_lowercase();
    let cut = ["x64", "x86", "win64", "win32", "arm64", "64", "32"].iter().find(|a| lower.ends_with(*a)).map_or(0, |a| a.len());
    let head = stem[..stem.len() - cut].trim_end_matches(['.', '-', '_', ' ']);
    if head.is_empty() {
        stem
    } else {
        head
    }
}

/// 这些程序属于哪个软件，给出产品名和公司。
/// 以产品名命名的程序分量最重；其次看有几个程序写了同一个产品名。分数一样时取短的名字：QQ 和 QQEX 里取 QQ
pub fn main_product<'a>(programs: impl IntoIterator<Item = &'a Program>) -> Option<(&'a str, &'a str)> {
    let mut scores: HashMap<(&str, &str), usize> = HashMap::new();
    for p in programs.into_iter().filter(|p| !p.product.is_empty()) {
        *scores.entry((&p.product, &p.company)).or_default() += if p.named_after(&p.product) { 4 } else { 1 };
    }
    scores.into_iter().max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0 .0.len().cmp(&a.0 .0.len())).then_with(|| b.0.cmp(&a.0))).map(|(k, _)| k)
}

/// 系统“已安装的应用”里登记的名字和图标位置（“C:\\x\\y.exe,0”）
#[derive(Clone, Debug, Default)]
pub struct Registered {
    pub name: String,
    pub icon: String,
}

/// 认一个程序文件是哪个软件的，手上有的线索。名字都已经整理过（clean_name）
pub struct Facts<'a> {
    pub file: &'a str,
    pub company: &'a str,
    pub product: &'a str,
    pub description: &'a str,
    /// 它装在哪个“已安装的应用”的文件夹里
    pub registered: Option<&'a Registered>,
    /// 同一个文件夹和上一级文件夹里的程序。只有菜单组件（DLL）才看
    pub nearby: &'a [Program],
}

/// 认出来的软件：名字，和该去哪些文件里取图标（“路径,序号”，按先后试）
#[derive(Debug, PartialEq)]
pub struct Identity {
    pub name: String,
    pub icons: Vec<String>,
}

/// 组件的说明里常见的结尾：“NVIDIA Shell Extensions”“Doubao Context Menu”。说的是它是什么东西，不是哪个软件
const COMPONENT_WORDS: &[&str] = &["shellext", "contextmenu", "外壳扩展", "右键菜单", "右键扩展"];
/// 英文的说法很多（“Shell Integration library”“Explorer Extension Library”），都是用这些词拼的。
/// 连着两个以上才算：“Nilesoft Shell”“Open-Shell Menu”是正经的软件名
const COMPONENT_PARTS: &[&str] = &["shell", "explorer", "context", "menu", "extension", "extensions", "handler", "integration", "library", "dll", "module", "component"];

/// 去掉这种结尾后剩下的名字：“NVIDIA Shell Extensions” → “NVIDIA”。没有这种结尾就给 None
pub fn component_subject(name: &str) -> Option<&str> {
    let lower = name.to_ascii_lowercase();
    let tidy = |head: usize| {
        let head = name[..head].trim_end_matches([' ', '-', '.', '_']);
        head.strip_suffix("'s").unwrap_or(head)
    };
    if let Some(w) = COMPONENT_WORDS.iter().find(|w| lower.ends_with(*w)) {
        return Some(tidy(name.len() - w.len()));
    }
    let mut head = lower.trim_end();
    let mut parts = 0;
    while let Some(w) = COMPONENT_PARTS.iter().find(|w| head.strip_suffix(*w).is_some_and(|h| h.is_empty() || h.ends_with(' '))) {
        head = head[..head.len() - w.len()].trim_end();
        parts += 1;
    }
    (parts > 1).then(|| tidy(head.len()))
}

/// 组件登记的一段文字（注册表里的键名、CLSID 的说明）能不能直接当名字给人看。这些多半是写给程序员的
/// （Google Drive 的写着“DriveFS 28 or later”）：说到了软件的名字才算，中文的也算。
/// 只有一个词的要以软件名开头：“TortoiseGit”可以，“ANotepad++64”是为了排在前面起的
pub fn readable_for(text: &str, software: &str) -> bool {
    if !text.is_ascii() {
        return true;
    }
    if text.trim().contains(' ') {
        return related(text, software);
    }
    let (a, b) = (squash(text), squash(software));
    !a.is_empty() && !b.is_empty() && (a.starts_with(&b) || b.contains(&a))
}

/// 出品公司里不像名字的部分：“Don HO don.h@free.fr”去掉邮箱；整个写的是网址（https://winmerge.org）时给空的；
/// 给个人开发者的证书上写的是“Open Source Developer Sven Strickroth”，只留名字
pub fn maker(company: &str) -> String {
    let lower = company.to_lowercase();
    if ["http://", "https://", "www."].iter().any(|w| lower.starts_with(w)) {
        return String::new();
    }
    let name = company.split_whitespace().filter(|w| !w.contains('@')).collect::<Vec<_>>().join(" ");
    let own = name.strip_prefix("Open Source Developer").map(|n| n.trim_start_matches([',', ' '])).filter(|n| !n.is_empty()).map(str::to_string);
    own.unwrap_or(name)
}

/// 两个名字说的是不是同一个软件：“Visual Studio Code”和“Microsoft Visual Studio Code (User)”
pub fn related(a: &str, b: &str) -> bool {
    let (a, b) = (squash(a), squash(b));
    !a.is_empty() && !b.is_empty() && (a.contains(&b) || b.contains(&a))
}

/// 组件写的产品名是不是它自己的代号：和文件名一样，或者以它结尾（gvimext.dll 写着“Tianmiao Hu's gvimext”，
/// 迅雷的 shl_ext_1.0.0.12.dll 写着“shl_ext Shell Extension”）。说的是组件，不是软件
pub fn is_code_name(product: &str, file: &str) -> bool {
    let stem = file_stem(file).map(clean_stem).map(squash).unwrap_or_default();
    let subject = component_subject(product).filter(|n| !n.is_empty()).unwrap_or(product);
    !stem.is_empty() && squash(subject).ends_with(&stem)
}

/// 产品名是不是软件名后面又接了几个词，说的是它的一部分：“Adobe Acrobat Elements”是“Adobe Acrobat”的
fn part_of(product: &str, software: &str) -> bool {
    product.strip_prefix(software).is_some_and(|rest| rest.starts_with(' '))
}

/// 一个程序文件是哪个软件的。对所有软件都是同一套规则，只看线索，不认具体是谁：
/// - 名字：文件里写的产品名 → 没写或写的是模板名时，用“已安装的应用”里的 → 文件说明 → 文件名。
///   菜单组件写的产品名常常只是组件的代号（Bandizip 的写着 BdzShell）：旁边没有别的程序叫这个名字时，
///   改用同一家公司、以产品名命名的主程序的名字，没有主程序再用“已安装的应用”里的
/// - 图标：主程序的 → 软件自己登记的 → 写着同一个产品名的程序的 → 菜单组件自己的。
///   别的程序（同一家公司的小工具、卸载程序）的不借：拿错比没有更糟，没有时界面显示字母图标
pub fn identify(f: &Facts) -> Identity {
    let component = f.file.to_lowercase().ends_with(".dll");
    let template = template_product(f.product);
    // 软件自己就叫“Link Shell Extension”的，登记的也是这个名字，不去掉结尾
    let subject = |name| {
        if component && !f.registered.is_some_and(|r| squash(&r.name) == squash(name)) {
            component_subject(name).filter(|n| !n.is_empty()).unwrap_or(name)
        } else {
            name
        }
    };
    let mut name = if template.is_some() { "" } else { f.product };
    let stem = file_stem(f.file).map(clean_stem).unwrap_or_default();
    if component && !name.is_empty() && !f.nearby.iter().any(|p| p.product == name) {
        let own = is_code_name(name, f.file);
        let main_of = |ours: &dyn Fn(&Program) -> bool| main_product(f.nearby.iter().filter(|p| ours(p))).map(|(n, _)| n).filter(|n| f.nearby.iter().any(|p| p.product == *n && p.named_after(n)));
        let main = main_of(&|p| !f.company.is_empty() && p.company == f.company);
        let registered = f.registered.map(|r| r.name.as_str()).filter(|r| !r.is_empty() && (own || !related(r, name) || part_of(name, r)));
        // 组件是别人写的，和软件不是同一家：看旁边的主程序是谁
        name = main.or(registered).or_else(|| main_of(&|_| true).filter(|_| own)).unwrap_or(name);
    }
    let registered = f.registered.map_or("", |r| &r.name);
    let name = [name, registered, template.unwrap_or_default(), f.description, stem].into_iter().find(|n| !n.is_empty()).unwrap_or_default();
    let name = subject(name);

    let ours = |p: &&Program| f.company.is_empty() || p.company.is_empty() || p.company == f.company || p.product == name;
    let main = f.nearby.iter().filter(ours).filter(|p| p.named_after(name)).map(|p| p.path.clone());
    let registered = f.registered.map(|r| r.icon.clone()).filter(|i| !i.is_empty() && !is_uninstaller(i));
    let same_product = f.nearby.iter().filter(ours).filter(|p| p.product == name && !is_uninstaller(&p.path)).map(|p| p.path.clone());
    let own = f.file.to_string();
    let mut icons: Vec<String> = Vec::new();
    let order: Vec<String> = if component { main.chain(registered).chain(same_product).chain([own]).collect() } else { [own].into_iter().chain(registered).collect() };
    for i in order {
        if !icons.contains(&i) {
            icons.push(i);
        }
    }
    Identity { name: name.to_string(), icons }
}

/// 卸载程序：unins000.exe、Uninstall.exe。它的图标常是垃圾桶，不能代表软件
pub fn is_uninstaller(path: &str) -> bool {
    file_stem(path).is_some_and(|s| s.to_lowercase().starts_with("unins"))
}

/// 命令行开头的程序路径：“"D:\x\unins000.exe" /S” → D:\x\unins000.exe。MsiExec.exe /X{…} 这种不带目录的给 None
pub fn program_in_command(cmd: &str) -> Option<&str> {
    let c = cmd.trim();
    let path = match c.strip_prefix('"') {
        Some(rest) => &rest[..rest.find('"')?],
        None => {
            // 只改 ASCII 大小写，字节位置不变
            let end = c.to_ascii_lowercase().find(".exe").map_or(c.len(), |i| i + 4);
            &c[..end]
        }
    };
    let path = path.trim();
    path.contains('\\').then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_name_the_software() {
        let doubao = r"C:\Users\k\AppData\Local\Temp\doubao_ext\2.17.10\shellext.dll";
        assert_eq!(meaningful_leaf(parent_dir(doubao).unwrap()), Some("doubao_ext"));
        assert!(folder_words("doubao_ext").contains(&"doubao".to_string()));
        assert_eq!(folder_words("Quark"), vec!["quark".to_string()]);
        assert!(folder_words("x64").is_empty());
        assert_eq!(app_key("Doubao").as_deref(), Some("doubao"));
        assert_eq!(app_key("DoubaoIME").as_deref(), Some("doubaoime"));
        assert_eq!(app_key("bin"), None);
        assert_eq!(meaningful_leaf(r"D:\Program Files\Tencent\Yuanbao\2.83.10.613"), Some("Yuanbao"));
        assert_eq!(meaningful_leaf(r"D:\"), None);
        assert!(is_version("2.17.10") && is_version("v1.2") && !is_version("Quark") && !is_version("x64"));
    }

    #[test]
    fn names_lose_versions_and_timestamps() {
        assert_eq!(clean_app_name("7-Zip 24.09 (x64)"), "7-Zip");
        assert_eq!(clean_app_name("豆包"), "豆包");
        assert_eq!(clean_app_name("PixPin 版本 3.7.4.8"), "PixPin");
        assert_eq!(clean_app_name("PowerToys (Preview) x64"), "PowerToys");
        assert_eq!(clean_app_name("Trae CN (User)"), "Trae CN");
        assert_eq!(clean_app_name("Power User"), "Power User");
        assert_eq!(clean_app_name("2048"), "2048");
        assert_eq!(clean_app_name("IrfanView 64-bit for Win7, Win8, Win10, Win11"), "IrfanView");
        assert_eq!(clean_app_name("Git for Windows"), "Git");
        assert_eq!(clean_app_name("Tools for Windows Apps"), "Tools for Windows Apps");
        assert_eq!(clean_stem("quarkshellext_20261211103435"), "quarkshellext");
        assert_eq!(clean_stem("foo-1.2.3"), "foo");
        assert_eq!(clean_stem("shellext"), "shellext");
        assert_eq!(clean_stem("7-zip"), "7-zip");
    }

    #[test]
    fn programs_in_commands() {
        assert_eq!(program_in_command(r#""D:\Program Files\Quark\unins000.exe" --brand-quark /SILENT"#), Some(r"D:\Program Files\Quark\unins000.exe"));
        assert_eq!(program_in_command(r"C:\Program Files\X\uninst.exe /S"), Some(r"C:\Program Files\X\uninst.exe"));
        assert_eq!(program_in_command("MsiExec.exe /X{1234}"), None);
    }

    fn program(path: &str, product: &str, company: &str) -> Program {
        Program { path: path.into(), product: product.into(), company: company.into() }
    }

    /// Bandizip 7.40 安装目录里的程序（data 是菜单组件所在的子文件夹）
    fn bandizip() -> Vec<Program> {
        const BI: &str = "Bandisoft International Inc.";
        vec![
            program(r"D:\Bandizip\data\Amsiman.x64.exe", "Archived Image Viewer", BI),
            program(r"D:\Bandizip\data\RegDll.x64.exe", "", ""),
            program(r"D:\Bandizip\data\web32.exe", "web32", "Bandisoft.com"),
            program(r"D:\Bandizip\Arkview.x64.exe", "Archived Image Viewer", BI),
            program(r"D:\Bandizip\Bandizip.exe", "Bandizip", BI),
            program(r"D:\Bandizip\bz.exe", "Bandizip", BI),
            program(r"D:\Bandizip\Uninstall.exe", "", "Bandisoft"),
            program(r"D:\Bandizip\Updater.exe", "Bandizip Updater", BI),
        ]
    }

    fn installed(name: &str, icon: &str) -> Registered {
        Registered { name: name.into(), icon: icon.into() }
    }

    #[test]
    fn a_menu_component_belongs_to_the_program_next_to_it() {
        let nearby = bandizip();
        assert_eq!(main_product(&nearby), Some(("Bandizip", "Bandisoft International Inc.")));
        let mut f = Facts { file: r"D:\Bandizip\data\bzshell.x64.dll", company: "Bandisoft International Inc.", product: "bzshell", description: "Bandizip msix shell menu dll", registered: None, nearby: &nearby };
        let found = identify(&f);
        assert_eq!(found.name, "Bandizip");
        assert_eq!(found.icons[0], r"D:\Bandizip\Bandizip.exe");
        assert!(!found.icons.iter().any(|i| i.contains("Amsiman") || i.contains("Arkview")), "icons of other programs are never borrowed");
        // 别家公司的组件不归它；没有别的线索时就是自己的名字，图标只能用自己的
        f.company = "Someone Else";
        assert_eq!(identify(&f), Identity { name: "bzshell".into(), icons: vec![f.file.into()] });
    }

    #[test]
    fn the_installed_apps_entry_names_what_the_file_does_not() {
        let netdisk = installed("百度网盘", r"D:\BaiduNetdisk\BaiduNetdisk.exe");
        let mut f = Facts { file: r"D:\BaiduNetdisk\sysres\YunShellCommand64.dll", company: "Baidu.com, Inc.", product: "BaiduYunGuanjia Application", description: "YunShellCommand", registered: Some(&netdisk), nearby: &[] };
        assert_eq!(identify(&f), Identity { name: "百度网盘".into(), icons: vec![netdisk.icon.clone(), f.file.into()] });
        f.registered = None;
        assert_eq!(identify(&f).name, "BaiduYunGuanjia");
        // 什么都没写
        f.product = "";
        assert_eq!(identify(&f).name, "YunShellCommand");
        f.description = "";
        assert_eq!(identify(&f).name, "YunShellCommand64");
    }

    #[test]
    fn popular_software_is_recognized() {
        const MS: &str = "Microsoft Corporation";
        let p = program;
        // 文件、公司、产品名、说明 | 已安装的应用 | 旁边的程序 | 该认成的名字、第一个该试的图标
        type Case = (&'static str, [&'static str; 3], Option<(&'static str, &'static str)>, Vec<Program>, &'static str, &'static str);
        let cases: Vec<Case> = vec![
            // DLL 自己的图标是“已同步”的角标
            (
                r"C:\OneDrive\26.218\FileSyncShell64.dll",
                [MS, "Microsoft OneDrive", "Microsoft OneDrive Shell Extension"],
                Some(("Microsoft OneDrive", r"C:\OneDrive\26.218\OneDriveSetup.exe,-101")),
                vec![p(r"C:\OneDrive\26.218\FileCoAuth.exe", "Microsoft OneDrive", MS), p(r"C:\OneDrive\OneDrive.App.exe", "OneDrive", MS), p(r"C:\OneDrive\OneDrive.exe", "Microsoft OneDrive", MS)],
                "Microsoft OneDrive",
                r"C:\OneDrive\OneDrive.exe",
            ),
            // 登记的图标是安装程序的，旁边有几十个同一产品的工具
            (
                r"C:\PowerToys\WinUI3Apps\PowerToys.PowerRenameExt.dll",
                [MS, "PowerToys", "PowerToys PowerRenameExt"],
                Some(("PowerToys", r"C:\Package Cache\PowerToysUserSetup-x64.exe,0")),
                vec![p(r"C:\PowerToys\WinUI3Apps\PowerToys.AdvancedPaste.exe", "PowerToys", MS), p(r"C:\PowerToys\PowerToys.Awake.exe", "PowerToys", MS), p(r"C:\PowerToys\PowerToys.exe", "PowerToys", MS)],
                "PowerToys",
                r"C:\PowerToys\PowerToys.exe",
            ),
            // 组件里什么都没写
            (
                r"D:\QQNT\extension\qq_explorer_command.dll",
                ["", "", ""],
                Some(("QQ", r"D:\QQNT\QQ.exe,0")),
                vec![p(r"D:\QQNT\QQ.exe", "QQ", "Tencent"), p(r"D:\QQNT\QQEX.exe", "QQEX", "Tencent"), p(r"D:\QQNT\Uninstall.exe", "", "")],
                "QQ",
                r"D:\QQNT\QQ.exe",
            ),
            (r"D:\PixPin\PixPinContextMenu\PixPinContextMenuExt.dll", ["", "", ""], Some(("PixPin", r"D:\PixPin\PixPin.exe")), vec![p(r"D:\PixPin\PixPin.exe", "", ""), p(r"D:\PixPin\unzip.exe", "", "")], "PixPin", r"D:\PixPin\PixPin.exe"),
            // 旁边没有程序，登记的名字更长
            (
                r"D:\VS Code\5333c1dd67\appx\code_explorer_command_x64.dll",
                [MS, "Visual Studio Code", "Visual Studio Code"],
                Some(("Microsoft Visual Studio Code", r"D:\VS Code\Code.exe")),
                vec![],
                "Visual Studio Code",
                r"D:\VS Code\Code.exe",
            ),
            // 登记的图标是整个 Office 的安装程序，Word 就用 Word 的
            (r"C:\Office16\WINWORD.EXE", [MS, "Microsoft Office", "Microsoft Word"], Some(("Microsoft Office LTSC", r"C:\ClickToRun\OfficeClickToRun.exe")), vec![], "Microsoft Office", r"C:\Office16\WINWORD.EXE"),
            // 旁边只有别家的 7z.exe：不借，用自己的
            (r"C:\NVIDIA App\NvCpl\nvui.dll", ["NVIDIA Corporation", "NVIDIA App", ""], None, vec![p(r"C:\NVIDIA App\7z.exe", "7-Zip", "Igor Pavlov")], "NVIDIA App", r"C:\NVIDIA App\NvCpl\nvui.dll"),
            (r"C:\Driver\nvshext.dll", ["NVIDIA Corporation", "NVIDIA Shell Extensions", ""], None, vec![], "NVIDIA", r"C:\Driver\nvshext.dll"),
            // 组件是另一个人写的，写着组件自己的名字
            (
                r"C:\vim\vim92\GvimExt64\gvimext.dll",
                ["Tianmiao Hu's Developer Studio", "Tianmiao Hu's gvimext context menu extension", "A small project for the context menu of gvim!"],
                None,
                vec![p(r"C:\vim\vim92\gvim.exe", "Vim", "Vim Developers"), p(r"C:\vim\vim92\vim.exe", "Vim", "Vim Developers"), p(r"C:\vim\vim92\xxd.exe", "", "")],
                "Vim",
                r"C:\vim\vim92\vim.exe",
            ),
            (
                r"C:\WinMerge\WinMergeContextMenu.dll",
                ["https://winmerge.org", "WinMerge Shell Integration library", "WinMerge Shell Integration library"],
                Some(("WinMerge", r"C:\WinMerge\WinMergeU.exe")),
                vec![p(r"C:\WinMerge\WinMergeU.exe", "WinMerge", "https://winmerge.org")],
                "WinMerge",
                r"C:\WinMerge\WinMergeU.exe",
            ),
            // 组件放在公用的文件夹里，写的是代号
            (
                r"C:\Common Files\Thunder Network\addins\shl_ext_1.0.0.12.dll",
                ["深圳市迅雷网络技术有限公司", "shl_ext Shell Extension", "shl_ext Context Menu Handler"],
                Some(("迅雷", r"C:\Thunder\Program\Thunder.exe")),
                vec![],
                "迅雷",
                r"C:\Thunder\Program\Thunder.exe",
            ),
            // 组件写的是软件的一部分
            (
                r"C:\Adobe\Acrobat DC\Acrobat Elements\ContextMenuShim64.dll",
                ["Adobe Systems Inc.", "Adobe Acrobat Elements", ""],
                Some(("Adobe Acrobat", r"C:\Adobe\Acrobat DC\Acrobat\Acrobat.exe")),
                vec![],
                "Adobe Acrobat",
                r"C:\Adobe\Acrobat DC\Acrobat\Acrobat.exe",
            ),
            // 软件自己就叫这个名字
            (r"C:\LSE\HardlinkShellExt.dll", ["schinagl.priv.at", "Link Shell Extension", ""], Some(("Link Shell Extension", r"C:\LSE\LSEConfig.exe")), vec![], "Link Shell Extension", r"C:\LSE\LSEConfig.exe"),
            // 程序（不是组件）的名字里有这些词的，是正经的软件名
            (r"C:\EcMenu\EcMenu.exe", ["www.sordum.org", "Easy Context Menu", ""], None, vec![], "Easy Context Menu", r"C:\EcMenu\EcMenu.exe"),
        ];
        for (file, [company, product, description], app, nearby, name, icon) in cases {
            let app = app.map(|(n, i)| installed(n, i));
            let found = identify(&Facts { file, company, product, description, registered: app.as_ref(), nearby: &nearby });
            assert_eq!((found.name.as_str(), found.icons[0].as_str()), (name, icon), "{file}");
        }
        // 登记的图标是卸载程序的，不用
        let zcode = installed("ZCode", r"D:\ZCode\uninstallerIcon.ico");
        assert_eq!(identify(&Facts { file: r"D:\ZCode\ext.dll", company: "ZCode", product: "ZCode", description: "", registered: Some(&zcode), nearby: &[] }).icons, [r"D:\ZCode\ext.dll"]);
    }

    #[test]
    fn a_good_product_name_is_kept() {
        let seven = vec![program(r"C:\7-Zip\7z.exe", "7-Zip", "Igor Pavlov"), program(r"C:\7-Zip\7zFM.exe", "7-Zip", "Igor Pavlov"), program(r"C:\7-Zip\Uninstall.exe", "7-Zip", "Igor Pavlov")];
        let app = installed("7-Zip", r"C:\7-Zip\7zFM.exe");
        let f = Facts { file: r"C:\7-Zip\7-zip.dll", company: "Igor Pavlov", product: "7-Zip", description: "7-Zip Shell Extension", registered: Some(&app), nearby: &seven };
        let found = identify(&f);
        assert_eq!((found.name.as_str(), found.icons[0].as_str()), ("7-Zip", r"C:\7-Zip\7zFM.exe"));
        assert!(!found.icons.iter().any(|i| i.contains("Uninstall")));
        // 登记的名字更长也不改：已经是同一个软件
        let code = installed("Microsoft Visual Studio Code (User)", r"C:\Code\Code.exe");
        let f = Facts { file: r"C:\Code\menu.dll", company: "Microsoft Corporation", product: "Visual Studio Code", description: "", registered: Some(&code), nearby: &[] };
        assert_eq!(identify(&f).name, "Visual Studio Code");
        // 程序（不是组件）先用自己的图标
        let f = Facts { file: r"C:\Git\git-bash.exe", company: "The Git Development Community", product: "Git", description: "Git for Windows", registered: None, nearby: &[] };
        assert_eq!(identify(&f).icons, [r"C:\Git\git-bash.exe"]);
    }

    #[test]
    fn main_program_is_named_after_the_product() {
        assert!(program(r"D:\Bandizip\Bandizip.exe", "Bandizip", "").named_after("Bandizip"));
        assert!(program(r"C:\Notepad++\notepad++.exe", "Notepad++", "").named_after("Notepad++"));
        assert!(program(r"C:\Everything\Everything64.exe", "", "").named_after("Everything"));
        assert!(!program(r"D:\Bandizip\Arkview.x64.exe", "", "").named_after("Bandizip"));
        assert!(!program(r"D:\x\百度.exe", "", "").named_after(""));
        assert_eq!(without_arch("Arkview.x64"), "Arkview");
        assert_eq!(without_arch("64"), "64");
        assert!(is_uninstaller(r"D:\x\unins000.exe,0") && is_uninstaller(r"D:\x\Uninstall.exe") && !is_uninstaller(r"D:\x\Union.exe"));
    }

    #[test]
    fn component_words_are_told_apart_from_names() {
        for (text, subject) in [
            ("NVIDIA Shell Extensions", "NVIDIA"),
            ("Doubao Context Menu", "Doubao"),
            ("WinMerge Shell Integration library", "WinMerge"),
            ("LockHunter's Explorer Extension Library", "LockHunter"),
            ("PixPinContextMenu", "PixPin"),
            ("Shell Extension", ""),
        ] {
            assert_eq!(component_subject(text), Some(subject), "{text}");
        }
        for name in ["Nilesoft Shell", "Open-Shell Menu", "Total Commander", "ShellExView", "Bookshell extension"] {
            assert_eq!(component_subject(name), None, "{name}");
        }
        assert!(readable_for("Beyond Compare 5", "Beyond Compare") && readable_for("Scan with Malwarebytes", "Malwarebytes") && readable_for("腾讯文档助手", "QQ"));
        assert!(!readable_for("DriveFS 28 or later", "Google Drive") && !readable_for("ANotepad++64", "Notepad++") && readable_for("TortoiseGit", "TortoiseGit") && readable_for("OneDrive", "Microsoft OneDrive"));
        assert_eq!(maker("Don HO don.h@free.fr"), "Don HO");
        assert_eq!(maker("https://winmerge.org"), "");
        assert_eq!(maker("Open Source Developer, Sven Strickroth"), "Sven Strickroth");
        assert_eq!(maker("Igor Pavlov"), "Igor Pavlov");
    }

    #[test]
    fn wizard_product_names_are_templates() {
        assert_eq!(template_product("BaiduYunGuanjia Application"), Some("BaiduYunGuanjia"));
        assert_eq!(template_product("Bandizip"), None);
        assert_eq!(template_product("Application"), None);
        assert_eq!(template_product("百度网盘"), None);
    }

    #[test]
    fn template_text_is_a_placeholder() {
        for s in ["TODO: <Company name>", "TODO: <产品名>", "<Company>", "Your Company", "CompanyName", "  ", "-", "N/A", "Unknown", "Product Name"] {
            assert!(is_placeholder(s), "{s}");
        }
    }

    #[test]
    fn real_names_are_kept() {
        for s in ["Tencent", "Bandisoft International Inc.", "深圳市迅雷网络技术有限公司", "voidtools", "Kakao", "ZCode", "OpenAI", "The Git Development Community", "Todoist"] {
            assert!(!is_placeholder(s), "{s}");
        }
    }
}
