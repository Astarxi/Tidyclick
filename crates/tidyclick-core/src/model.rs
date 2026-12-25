use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ops::Hive;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scene {
    File,
    Folder,
    Background,
    Image,
    Drive,
    /// 右键空白处的“新建”子菜单
    New,
    /// 右键文件或文件夹的“发送到”子菜单
    SendTo,
}

impl Scene {
    pub fn label(self) -> &'static str {
        match self {
            Scene::File => "文件",
            Scene::Folder => "文件夹",
            Scene::Background => "空白处",
            Scene::Image => "图片",
            Scene::Drive => "驱动器",
            Scene::New => "新建",
            Scene::SendTo => "发送到",
        }
    }
}

/// Modern：Win11 一级菜单；Classic：只在“显示更多选项”里
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Layer {
    Modern,
    Classic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemKind {
    /// HKCR\<类型>\shell\<命令>
    StaticVerb,
    /// HKCR\<类型>\shellex\ContextMenuHandlers\<名字>
    ShellEx,
    /// 应用包清单里的 desktop4:FileExplorerContextMenus（Win11 新菜单）
    Packaged,
    /// “新建”里的一种文件：HKCR\.xxx\ShellNew
    ShellNew,
    /// “发送到”文件夹里的一个文件
    SendTo,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub icon: Option<String>,
    pub system: bool,
}

impl Source {
    pub fn windows() -> Self {
        Source { id: "windows".into(), name: "Windows".into(), publisher: "Microsoft 系统自带".into(), icon: None, system: true }
    }
    pub fn unknown() -> Self {
        Source { id: "unknown".into(), name: "未知来源".into(), publisher: "找不到对应的程序文件".into(), icon: None, system: false }
    }
}

/// 注册表里的一个键
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyRef {
    pub hive: Hive,
    pub path: String,
}

impl KeyRef {
    pub fn display(&self) -> String {
        format!("{}\\{}", self.hive.full_name(), self.path)
    }
}

/// Shell 扩展被别的工具停用的一处
#[derive(Clone, Debug, PartialEq)]
pub enum Foreign {
    /// 默认值前面加了 “-”：{CLSID} 变成了 -{CLSID}
    Dashed(KeyRef),
    /// 整个键被挪了地方：挪到旁边的 -ContextMenuHandlers 下（ContextMenuManager 的做法），
    /// 或者键名前加了 “-”。from 是现在的位置，to 是原来的位置（同一个 hive）
    Moved { from: KeyRef, to: String },
}

/// 开关一项时要动哪里
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Target {
    /// 静态命令：在每个键上加 / 删 LegacyDisable
    Verbs(Vec<KeyRef>),
    /// 打包扩展：把 CLSID 加进 Shell Extensions\Blocked
    Clsid(String),
    /// 经典 Shell 扩展：同样用 Blocked 关闭；打开时顺带把别的工具停用的那几处恢复。
    /// active：扫描时至少有一处没被别的工具停用
    Handler { clsid: String, foreign: Vec<Foreign>, active: bool },
    /// “新建”：这些键下的 ShellNew 改名为 -ShellNew 就不再出现（和 ContextMenuManager 一样）
    ShellNew(Vec<KeyRef>),
    /// “发送到”：给这个文件加上隐藏属性
    File(String),
    #[default]
    None,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuItem {
    pub id: String,
    pub name: String,
    pub kind: ItemKind,
    pub layer: Layer,
    pub scenes: Vec<Scene>,
    pub enabled: bool,
    pub source: Source,
    pub icon: Option<String>,
    pub submenu: bool,
    pub extended: bool,
    pub needs_restart: bool,
    pub needs_admin: bool,
    pub detail: String,
    pub locations: Vec<String>,
    /// 只对这些扩展名的文件出现（小写、带点）；空表示这个位置的所有文件都会出现
    pub file_types: Vec<String>,
    /// 注册表里的原名。只有界面上换了更好懂的名字时才有，比如 Shell 扩展的键名 YunShellExt
    pub raw_name: Option<String>,
    /// 是被别的工具（或管理员）停用的，不是在 Tidyclick 里关的
    #[serde(default)]
    pub foreign: bool,
    /// 菜单项背后的程序文件（找得到的话），详情里可以“在文件夹中显示”
    #[serde(default)]
    pub file: Option<String>,
    /// 是在 Tidyclick 里添加的（见 custom.rs），可以删除
    #[serde(default)]
    pub custom: bool,
    /// Windows 没有提供关闭它的方法，只能看（比如新版画图、记事本在应用包里自带的“新建”项）
    #[serde(default)]
    pub locked: bool,
    /// 背后的程序文件已经不在了，多半是软件卸载后留下的。盘没插上、没有权限看的不算
    #[serde(default)]
    pub missing: bool,
    /// 应用自己在这些位置把它藏起来了：右键示例对象时它的组件说不显示（比如 PowerToys 里关掉的功能）
    #[serde(default)]
    pub hidden_in: Vec<Scene>,
    /// 打包扩展在这些位置上显示的文字和 name 不一样：同一个组件按右键的是什么给不同的文字
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub titles: BTreeMap<Scene, String>,
    /// Windows 生成经典菜单时，这个 Shell 扩展单独加进来的行（按位置）。它现在关着、要在预览里打开时用这些文字。
    /// 由组件处理的静态命令，这里是组件给的文字，见 classic::component_of
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub menu_rows: BTreeMap<Scene, Vec<ClassicRow>>,
    /// 右键菜单里这一项前面真正显示的小图标（PNG data URL），生成经典菜单时读到的
    #[serde(default)]
    pub menu_icon: Option<String>,
    /// 右键时要等这个 Shell 扩展多久（毫秒），生成经典菜单时实测的，几个位置里取最长的
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_ms: Option<u32>,
    /// 打包扩展问它显不显示（GetState）时出错了。资源管理器的经典菜单里不放这种项（比如文件夹上的 Bandizip）
    #[serde(default)]
    pub state_failed: bool,
    #[serde(skip)]
    pub target: Target,
}

impl MenuItem {
    /// 历史记录里的一行说明：Git for Windows · 文件夹、空白处 · 经典菜单
    pub fn describe(&self) -> String {
        match self.kind {
            ItemKind::ShellNew => return format!("{} · “新建”菜单", self.source.name),
            ItemKind::SendTo => return format!("{} · “发送到”菜单", self.source.name),
            _ => {}
        }
        let scenes: Vec<&str> = self.scenes.iter().map(|s| s.label()).collect();
        let layer = match self.layer {
            Layer::Modern => "Win11 一级菜单",
            Layer::Classic => "经典菜单",
        };
        format!("{} · {} · {}", self.source.name, scenes.join("、"), layer)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OsInfo {
    pub build: u32,
    pub win11: bool,
}

/// Windows 自己生成的经典菜单（“显示更多选项”那一页）里的一行。
/// 扫描时在单独的进程里让 Windows 生成，只生成菜单，不执行任何命令
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassicRow {
    /// 菜单上的文字，去掉了表示快捷键的 &；分隔线为空
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sep: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub submenu: bool,
    /// 只有按住 Shift 右键才出现
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub extended: bool,
    /// 命令的名字（静态命令的键名，打包扩展的 CLSID），认是谁加的用
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verb: Option<String>,
    /// 这一行来自列表里的哪一项；Windows 自己的（打开、剪切、属性…）为空
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    /// 菜单里这一行前面的小图标（PNG data URL），16px 上下，随系统缩放
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// 图标是扩展在菜单弹出时自己画的，生成菜单时读不到
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drawn: bool,
    /// 子菜单里的行，只记一层。有的软件（和 Windows 的“发送到”“新建”）等展开时才往里加，这里就是空的
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ClassicRow>,
}

impl ClassicRow {
    pub fn separator() -> Self {
        ClassicRow { sep: true, ..Default::default() }
    }
}

/// 桌面右键菜单“查看”里勾着的那几项
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopView {
    /// 图标的边长：大图标 96、中等图标 48、小图标 32，按住 Ctrl 滚滚轮时是别的数
    pub icon_size: u32,
    pub auto_arrange: bool,
    pub snap_to_grid: bool,
    pub show_icons: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub items: Vec<MenuItem>,
    pub classic_menu: bool,
    /// 以前设成了默认显示经典菜单，Windows 更新后不管用了（见 engine::classic_lapsed）
    #[serde(default)]
    pub classic_lapsed: bool,
    /// 换上了 2026 年 11 月的新版右键菜单（见 win::new_menu）
    #[serde(default)]
    pub new_menu: bool,
    pub elevated: bool,
    /// 以别的账户的管理员身份运行时，改的是谁的菜单（登录名）
    #[serde(default)]
    pub acting_for: Option<String>,
    pub os: OsInfo,
    pub scanned_at: u64,
    /// 扫描前顺带处理了什么要告诉用户的事，比如上次的改动没写完、已经自动退回
    #[serde(default)]
    pub notice: Option<String>,
    /// 系统自己的文件夹图标（PNG data URL），预览“新建”里的“文件夹”用
    #[serde(default)]
    pub folder_icon: Option<String>,
    /// 右键这些位置时 Windows 自己会显示“发送到我的手机”（手机连接）
    #[serde(default)]
    pub phone_scenes: Vec<Scene>,
    /// 有应用给图片提供“AI 操作”（照片、画图）
    #[serde(default)]
    pub ai_actions: bool,
    /// 桌面现在的“查看”设置，预览里照着打勾。读不到时为空
    #[serde(default)]
    pub desktop: Option<DesktopView>,
    /// 预览上方示例对象的真实图标（PNG data URL）：报告.docx、截图.png、磁盘。文件夹用 folder_icon
    #[serde(default)]
    pub sample_icons: BTreeMap<Scene, String>,
    /// Win11 右键菜单里 Windows 自己那些行的图标，从这台电脑上读的（见 win::menuicons）。读不到的没有
    #[serde(default)]
    pub menu_icons: BTreeMap<String, MenuIcon>,
    /// “打开”那一行的图标：默认打开它的那个软件的，读不到图标时为空。没有软件能打开的位置不在里面。没问过时整个为空
    #[serde(default)]
    pub open_icons: Option<BTreeMap<Scene, Option<String>>>,
    /// Windows 自己生成的经典菜单，按位置。没生成出来（出错、超时、Win10 以外的特殊情况）的位置没有，预览按注册表猜
    #[serde(default)]
    pub classic_rows: BTreeMap<Scene, Vec<ClassicRow>>,
    /// 生成 classic_rows 时关着的项。它们现在开着的话，菜单里还没有它们，预览要补上
    #[serde(default)]
    pub classic_off: Vec<String>,
}

/// 菜单里的一个小图标，浅色、深色菜单各用一份（data URL）
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuIcon {
    pub light: String,
    pub dark: String,
}

/// 重启资源管理器前要提醒用户的情况
#[derive(Clone, Copy, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorerStatus {
    /// 打开着的文件夹窗口数，重启时会被关掉
    pub windows: u32,
    /// 有复制、移动、删除之类的文件操作正在进行
    pub busy: bool,
}

impl ScanResult {
    pub fn find(&self, id: &str) -> Option<&MenuItem> {
        self.items.iter().find(|i| i.id == id)
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingChange {
    pub item_id: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyRequest {
    pub changes: Vec<PendingChange>,
    pub classic_menu: Option<bool>,
    pub restart_explorer: bool,
}
