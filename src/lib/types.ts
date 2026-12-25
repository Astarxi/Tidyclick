// 前后端共用的数据结构。Rust 端用 serde(rename_all = "camelCase") 输出同样的字段。

/** new：右键空白处的“新建”子菜单；sendTo：右键文件的“发送到”子菜单 */
export type Scene = 'file' | 'folder' | 'background' | 'image' | 'drive' | 'new' | 'sendTo';

/** 左边导航里的一页：某个右键位置，或者“全部软件” */
export type Page = Scene | 'all';

/** modern：Win11 一级菜单；classic：只在“显示更多选项”（经典菜单）里出现 */
export type Layer = 'modern' | 'classic';

/**
 * staticVerb：注册表里的静态命令；shellEx：经典 Shell 扩展；packaged：Win11 打包扩展（IExplorerCommand）；
 * shellNew：“新建”里的一种文件；sendTo：“发送到”文件夹里的一个文件
 */
export type ItemKind = 'staticVerb' | 'shellEx' | 'packaged' | 'shellNew' | 'sendTo';

export interface Source {
  id: string;
  name: string;
  publisher: string;
  /** exe / dll / 应用包自带的图标，data URL */
  icon?: string | null;
  system: boolean;
}

export interface MenuItem {
  id: string;
  name: string;
  kind: ItemKind;
  layer: Layer;
  scenes: Scene[];
  enabled: boolean;
  source: Source;
  icon?: string | null;
  submenu: boolean;
  /** 只在按住 Shift 右键时出现 */
  extended: boolean;
  /** 改动后要重启资源管理器才生效 */
  needsRestart: boolean;
  /** 改动要写 HKLM，需要管理员权限 */
  needsAdmin: boolean;
  /** 命令行或 DLL 路径 */
  detail: string;
  /** 注册表位置，用于“在注册表中查看” */
  locations: string[];
  /** 只对这些扩展名的文件出现（小写、带点）；空数组表示这个位置的所有文件 */
  fileTypes: string[];
  /** 注册表里的原名。只有界面上换了更好懂的名字时才有 */
  rawName?: string | null;
  /** 是被别的工具（或管理员）停用的，不是在 Tidyclick 里关的 */
  foreign?: boolean;
  /** 菜单项背后的程序文件（找得到的话） */
  file?: string | null;
  /** 在 Tidyclick 里添加的，可以删除 */
  custom?: boolean;
  /** Windows 没有提供关闭它的方法，只能看（比如新版画图、记事本在应用包里自带的“新建”项） */
  locked?: boolean;
  /** 背后的程序文件已经不在了，多半是软件卸载后留下的 */
  missing?: boolean;
  /** 应用自己在这些位置把它藏起来了（比如 PowerToys 里关掉的功能），右键时不会出现 */
  hiddenIn?: Scene[];
  /** 打包扩展在这些位置上的文字和 name 不一样（Bandizip 在桌面空白处是“新建文件夹”） */
  titles?: Partial<Record<Scene, string>>;
  /** Windows 生成经典菜单时，这个 Shell 扩展单独加进来的行。它现在关着、在预览里打开时用这些文字 */
  menuRows?: Partial<Record<Scene, ClassicRow[]>>;
  /** 右键菜单里这一项前面真正显示的小图标（16px 上下），生成经典菜单时读到的 */
  menuIcon?: string | null;
  /** 右键时要等这个 Shell 扩展多久（毫秒），在这台电脑上实测的 */
  costMs?: number | null;
  /** 打包扩展问它显不显示时出错了；资源管理器的经典菜单里不放这种项 */
  stateFailed?: boolean;
}

/** Windows 自己生成的经典菜单里的一行（扫描时让 Windows 生成，只生成、不执行） */
export interface ClassicRow {
  label?: string;
  sep?: boolean;
  submenu?: boolean;
  /** 只有按住 Shift 右键才出现 */
  extended?: boolean;
  /** 命令名：静态命令的键名，打包扩展的 CLSID */
  verb?: string;
  /** 来自列表里的哪一项；Windows 自己的（打开、剪切、属性…）没有 */
  item?: string;
  /** 这一行前面的小图标 */
  icon?: string;
  /** 图标是扩展在菜单弹出时自己画的，读不到 */
  drawn?: boolean;
  /** 子菜单里的行，只有一层。有的软件等展开时才往里加，这时没有 */
  children?: ClassicRow[];
}

export interface OsInfo {
  build: number;
  win11: boolean;
}

/** Windows 生成的经典菜单，扫描完一两秒后才到 */
export interface ClassicUpdate {
  scannedAt: number;
  classicRows: Partial<Record<Scene, ClassicRow[]>>;
  classicOff: string[];
  items: { id: string; name: string; rawName?: string | null; menuIcon?: string | null; hiddenIn: Scene[]; menuRows?: Partial<Record<Scene, ClassicRow[]>>; costMs?: number | null }[];
}

/** 桌面右键菜单“查看”里勾着的那几项 */
export interface DesktopView {
  /** 图标的边长：大图标 96、中等图标 48、小图标 32 */
  iconSize: number;
  autoArrange: boolean;
  snapToGrid: boolean;
  showIcons: boolean;
}

/** 菜单里的一个小图标，浅色、深色菜单各用一份 */
export interface MenuIcon {
  light: string;
  dark: string;
}

export interface ScanResult {
  items: MenuItem[];
  /** Win11 是否默认显示经典菜单 */
  classicMenu: boolean;
  /** 以前设成了默认显示经典菜单，Windows 更新后又回到了新菜单 */
  classicLapsed?: boolean;
  /** 换上了 2026 年 11 月的新版右键菜单（可以在 Windows 设置里自己调的那种） */
  newMenu?: boolean;
  elevated: boolean;
  /** 用另一个账户的管理员权限打开时，改的是谁的菜单（登录名） */
  actingFor?: string | null;
  os: OsInfo;
  scannedAt: number;
  /** 扫描前顺带处理了什么要告诉用户的事，比如上次的改动没写完、已经自动退回 */
  notice?: string | null;
  /** 系统自己的文件夹图标，预览“新建”里的“文件夹”用 */
  folderIcon?: string | null;
  /** 右键这些位置时 Windows 会显示“发送到我的手机” */
  phoneScenes?: Scene[];
  /** 有应用给图片提供“AI 操作” */
  aiActions?: boolean;
  /** 桌面现在的“查看”设置，预览里照着打勾。读不到时没有 */
  desktop?: DesktopView | null;
  /** 预览上方示例对象的真实图标：文件、图片、桌面、磁盘（文件夹用 folderIcon） */
  sampleIcons?: Partial<Record<Scene, string>>;
  /** Win11 右键菜单里 Windows 自己那些行的图标，从这台电脑上读的。没有的用自己画的 */
  menuIcons?: Record<string, MenuIcon>;
  /** “打开”那一行的图标：默认打开它的那个软件的，读不到图标时为 null。没有软件能打开的位置不在里面 */
  openIcons?: Partial<Record<Scene, string | null>> | null;
  /** Windows 自己生成的经典菜单，按位置。没有的位置预览按注册表猜 */
  classicRows?: Partial<Record<Scene, ClassicRow[]>>;
  /** 生成 classicRows 时关着的项 */
  classicOff?: string[];
}

/** 重启资源管理器前要提醒用户的情况 */
export interface ExplorerStatus {
  /** 打开着的文件夹窗口数，重启时会被关掉 */
  windows: number;
  /** 有复制、移动、删除之类的文件操作正在进行 */
  busy: boolean;
}

/** recovered：上次写到一半退出，没能自动退回的那部分 */
export type ChangeAction = 'disable' | 'enable' | 'added' | 'classicOn' | 'classicOff' | 'baseline' | 'recovered' | 'created' | 'removed';
export type SnapshotKind = 'baseline' | 'manual' | 'detected' | 'restore';

export interface ChangeRecord {
  id: string;
  action: ChangeAction;
  itemId?: string | null;
  name: string;
  detail: string;
  undone: boolean;
}

export interface Snapshot {
  id: string;
  time: number;
  title: string;
  kind: SnapshotKind;
  changes: ChangeRecord[];
}

export interface PendingChange {
  itemId: string;
  enabled: boolean;
}

export interface ApplyRequest {
  changes: PendingChange[];
  /** null 表示不改 */
  classicMenu: boolean | null;
  restartExplorer: boolean;
}

export interface State {
  scan: ScanResult;
  history: Snapshot[];
  /** 有改动要重启资源管理器才生效，但还没重启 */
  restartPending: boolean;
}

/** 自己添加一条“用某个程序打开” */
export interface CustomSpec {
  name: string;
  program: string;
  scenes: Scene[];
}

export interface ProgramInfo {
  name: string;
  icon: string | null;
}

export interface ApplyResult extends State {
  snapshotId: string;
  restarted: boolean;
}

export interface RestoreResult extends State {
  snapshotId: string;
  count: number;
}

/** conflict：要撤销的项在 Tidyclick 之外又被改过，需要用户确认后带 force 重试 */
export type ErrorCode = 'needsElevation' | 'notFound' | 'registry' | 'io' | 'unsupported' | 'conflict' | 'other';

export interface AppError {
  code: ErrorCode;
  message: string;
}

export function isAppError(e: unknown): e is AppError {
  return typeof e === 'object' && e !== null && 'code' in e && 'message' in e;
}
