import type { IconName } from '../../lib/icons';
import type { ClassicRow, DesktopView, MenuItem, Scene } from '../../lib/types';
import { t } from '../../lib/i18n';

export type PreviewMode = 'modern' | 'classic';

/** 比较菜单上的文字：去掉结尾的快捷键字母（(E)）、省略号和大小写差别 */
export const plainLabel = (s: string) =>
  s
    .replace(/[（(]\s*&?[A-Za-z0-9]\s*[)）]\s*(?=$|…|\.{3})/u, '')
    .replace(/(…|\.{3})\s*$/u, '')
    .replace(/\s+/g, ' ')
    .trim()
    .toLowerCase();

export type PreviewRow =
  | { type: 'sep'; key: string }
  | {
      type: 'item';
      key: string;
      label: string;
      /** 右边的快捷键；› 表示有子菜单 */
      hint?: string;
      /** 子菜单里能勾选的行：现在是哪一档（圆点）、开着（对勾）、没开（空着） */
      mark?: 'dot' | 'check' | 'off';
      icon?: IconName;
      /** Windows 自己这一行的图标叫什么（ScanResult.menuIcons），读得到就用它，读不到用 icon。只有 Win11 菜单里有图标 */
      native?: string;
      img?: string | null;
      item?: MenuItem;
      /** 同一个软件登记的另一项，和 item 只显示这一行：关掉 item 就轮到它，所以要一起关 */
      twins?: MenuItem[];
      /** 刚改动、还没应用 */
      changed?: boolean;
      /** 扫描时从 Windows 那里读到的子菜单 */
      children?: ClassicRow[];
      /** 收在这一行子菜单里的项，也能直接开关（新版菜单的“应用扩展”） */
      nested?: PreviewRow[];
    };

const sys = (key: string, label: string, icon?: IconName, hint?: string): PreviewRow => ({ type: 'item', key: `sys:${key}`, label, icon, native: icon && key, hint });
const sep = (key: string): PreviewRow => ({ type: 'sep', key: `sep:${key}` });

const CUT = { label: t('剪切'), icon: 'cut' as IconName, native: 'cut' };
const COPY = { label: t('复制'), icon: 'copy' as IconName, native: 'copy' };
const RENAME = { label: t('重命名'), icon: 'rename' as IconName, native: 'rename' };
const SHARE = { label: t('共享'), icon: 'share' as IconName, native: 'share' };
const DELETE = { label: t('删除'), icon: 'delete' as IconName, native: 'delete' };

/** Win11 菜单顶部的快捷图标行：文件夹没有“共享”，磁盘只能复制和重命名 */
export const quickBar = (scene: Scene) => (scene === 'drive' ? [COPY, RENAME] : scene === 'folder' ? [CUT, COPY, RENAME, DELETE] : [CUT, COPY, RENAME, SHARE, DELETE]);

/** 新建、发送到：预览的是子菜单本身 */
export const isSubmenuScene = (scene: Scene) => scene === 'new' || scene === 'sendTo';

export const hasQuickBar = (scene: Scene) => scene !== 'background' && !isSubmenuScene(scene);

/** 24H2 起顶部那排图标下面带文字，“压缩为 ZIP 文件”换成了带子菜单的“压缩到…”，“显示更多选项”后面不再写快捷键 */
export const LABELED_BUILD = 26100;

/** 右键图片时“AI 操作”只对这几种图片出现 */
const AI_TYPES = ['.jpg', '.jpeg', '.png'];

/** “授予访问权限”（经典菜单里的名字）。24H2 起它也出现在 Win11 一级菜单里，叫“共享对象” */
export const SHARE_WITH = 'shellex:{f81e9010-6ea4-11ce-a7ff-00aa003ca9f6}';

/**
 * Win11 一级菜单里 Windows 自带的那一段。和真的菜单一样，应用加的项排在它下面，单独一段。
 * extra：Windows 自己的经典命令里，同时出现在一级菜单里的项（比如“添加到收藏夹”）
 * share：“共享对象”，开着时才有
 */
function modernSystem(scene: Scene, opts: Pick<PreviewOpts, 'build' | 'ext' | 'phone' | 'ai' | 'newMenu'> & Pick<IconOpts, 'open'>, extra: PreviewRow[], share: PreviewRow | null): PreviewRow[] {
  const { build, newMenu } = opts;
  const zip = build >= LABELED_BUILD ? sys('zip', t('压缩到…'), 'archive', '›') : sys('zip', t('压缩为 ZIP 文件'), 'archive');
  const copypath = sys('copypath', t('复制文件地址'), 'path', 'Ctrl+Shift+C');
  const props = sys('props', t('属性'), 'props', 'Alt+Enter');
  // “打开”和真的菜单一样，用默认打开它的那个软件的图标；没有软件能打开时没有这一行
  const open: PreviewRow[] = opts.open && !(scene in opts.open) ? [] : [{ type: 'item', key: 'sys:open', label: t('打开'), icon: 'open', img: opts.open?.[scene], hint: 'Enter' }];
  const openwith = sys('openwith', t('打开方式'), 'openWith', '›');
  const elsewhere = [sys('newtab', t('在新标签页中打开'), 'plus'), sys('newwin', t('在新窗口中打开'), 'window')];
  const pin = [sys('pin', t('固定到快速访问'), 'pin'), sys('pinstart', t('固定到“开始”屏幕'), 'grid')];
  // 手机连接自己的“发送到我的手机”，扫描时问过它右键哪些东西时出现
  const phone = opts.phone?.includes(scene) ? [sys('phone', t('发送到我的手机'), 'phone')] : [];
  const shared = share ? [share] : [];
  switch (scene) {
    case 'background':
      // 预览的是桌面。文件夹窗口里的空白处多“分组依据”和“属性”，没有后面这两行
      return [sys('view', t('查看'), 'grid', '›'), sys('sort', t('排序方式'), 'sort', '›'), sys('refresh', t('刷新'), 'rotateRight'), sep('b1'), sys('new', t('新建'), 'plus', '›'), sep('b2'), sys('display', t('显示设置'), 'displaySettings'), sys('personalize', t('个性化'), 'brush')];
    case 'folder':
      return [...open, ...elsewhere, ...pin, zip, copypath, props];
    case 'drive':
      return [...open, ...elsewhere, ...extra, sys('format', t('格式化…'), 'eraser'), ...pin, props];
    case 'image': {
      // 新版菜单把旋转收了起来，要在 Windows 设置里打开；图片的操作都由应用提供，放在“应用扩展”里
      if (newMenu) return [...open, openwith, ...phone, zip, sys('wall', t('设置为桌面背景'), 'desktop'), ...extra, copypath, props];
      const ai = opts.ai && build >= LABELED_BUILD && AI_TYPES.includes(opts.ext) ? [sys('ai', t('AI 操作'), 'sparkle', '›')] : [];
      const rotate = [sys('rotate', t('向右旋转'), 'rotateRight'), sys('rotateLeft', t('向左旋转'), 'rotateLeft')];
      return [...open, openwith, ...ai, ...phone, ...shared, sys('wall', t('设置为桌面背景'), 'desktop'), ...rotate, ...extra, zip, copypath, props];
    }
    default:
      if (newMenu) return [...open, openwith, ...phone, zip, ...extra, copypath, props];
      return [...open, openwith, ...phone, ...shared, ...extra, zip, copypath, props];
  }
}

/** 经典菜单的骨架：before 放在第三方项之前，after 放在之后 */
function classicSkeleton(scene: Scene): { before: PreviewRow[]; after: PreviewRow[] } {
  switch (scene) {
    case 'background':
      return {
        before: [sys('view', t('查看'), undefined, '›'), sys('sort', t('排序方式'), undefined, '›'), sys('refresh', t('刷新')), sep('b1')],
        after: [sep('a1'), sys('new', t('新建'), undefined, '›'), sep('a2'), sys('props', t('属性'))],
      };
    case 'drive':
      return {
        before: [sys('open', t('打开')), sys('newwin', t('在新窗口中打开')), sep('b1')],
        after: [sep('a1'), sys('format', t('格式化…')), sys('copy', t('复制')), sep('a2'), sys('props', t('属性'))],
      };
    default:
      return {
        // 文件夹的经典菜单没有“打开方式”
        before: [sys('open', t('打开')), ...(scene === 'folder' ? [] : [sys('openwith', t('打开方式'), undefined, '›')]), sep('b1')],
        after: [
          sep('a1'),
          sys('sendto', t('发送到'), undefined, '›'),
          sep('a2'),
          sys('cut', t('剪切')),
          sys('copy', t('复制')),
          sep('a3'),
          sys('link', t('创建快捷方式')),
          sys('delete', t('删除')),
          sys('rename', t('重命名')),
          sep('a4'),
          sys('props', t('属性')),
        ],
      };
  }
}

/**
 * Windows 自己的经典命令里，Win11 一级菜单也会显示的。
 * 它们只登记了一次，所以列表里只有一项，关掉后两处都没有
 */
export const alsoInWin11Menu = (i: Pick<MenuItem, 'id'>) => i.id.startsWith('verb:pintohomefile:') || isBitLocker(i);

/** 磁盘上的“启用 BitLocker”“管理 BitLocker” */
const isBitLocker = (i: Pick<MenuItem, 'id'>) => /^verb:(encrypt|manage)-bde/.test(i.id);

/** 示例文件的扩展名：报告.docx → .docx */
export const sampleExt = (sample: string) => {
  const i = sample.lastIndexOf('.');
  return i < 0 ? '' : sample.slice(i).toLowerCase();
};

/** 右键这个示例文件时，这一项会不会出现（只对部分文件类型出现的项要看扩展名） */
export function matchesType(item: Pick<MenuItem, 'fileTypes'>, scene: Scene, ext: string) {
  if (scene !== 'file' && scene !== 'image') return true;
  return !item.fileTypes?.length || !ext || item.fileTypes.includes(ext);
}

/** 预览的是哪一种菜单 */
export interface PreviewOpts {
  /**
   * 按 Win11 的两级菜单来分：一级菜单只放打包扩展，“显示更多选项”里放经典扩展。
   * Win10，或者 Win11 设成了默认显示经典菜单时为 false：只有一个经典菜单，打包扩展也在里面。
   */
  win11: boolean;
  /** 按住 Shift 右键：多出平时隐藏的命令 */
  shift: boolean;
  /** 示例文件的扩展名 */
  ext: string;
  /** Windows 版本号，比如 26100。决定一级菜单长什么样 */
  build: number;
  /**
   * 2026 年 11 月起微软陆续换上的新版菜单：应用加的项默认收进“应用扩展”，底部是“自定义菜单”，
   * 没有“显示更多选项”，经典菜单要按住 Shift 右键。按 Windows 的默认排法画，用户在 Windows 设置里另外调过的看不到
   */
  newMenu?: boolean;
  /** 右键这些位置时 Windows 会显示“发送到我的手机” */
  phone?: Scene[];
  /** 有应用给图片提供“AI 操作” */
  ai?: boolean;
  /** 扫描时 Windows 自己生成的经典菜单，按位置。有的位置照它画，没有的按注册表猜 */
  classic?: Partial<Record<Scene, ClassicRow[]>>;
  /** 生成 classic 时关着的项 */
  classicOff?: string[];
}

const inScene = (i: MenuItem, scene: Scene) =>
  // 右键图片时，所有文件都有的项也会出现，所以图片场景的预览要把“文件”场景的项一起算上
  i.scenes.includes(scene) || (scene === 'image' && i.scenes.includes('file'));

/** 只有按住 Shift 右键才会出现的项 */
export function extendedItems(scene: Scene, items: MenuItem[], pending: Record<string, boolean>) {
  return items.filter((i) => i.extended && inScene(i, scene) && (i.id in pending ? pending[i.id] : i.enabled));
}

/** 这个位置、这一页菜单里会出现的项（不看扩展名） */
function candidates(scene: Scene, mode: PreviewMode, items: MenuItem[], pending: Record<string, boolean>, opts: Pick<PreviewOpts, 'win11' | 'shift'>) {
  const { win11 } = opts;
  return items.filter((i) => {
    if (!inScene(i, scene) || (i.extended && !opts.shift)) return false;
    const on = i.id in pending ? pending[i.id] : i.enabled;
    if (!on) return false;
    if (!win11) return true;
    return mode === 'modern' ? i.layer === 'modern' : i.layer === 'classic';
  });
}

/** 因为只对别的文件类型出现，这次预览里看不到的项 */
export function hiddenByType(scene: Scene, mode: PreviewMode, items: MenuItem[], pending: Record<string, boolean>, opts: PreviewOpts) {
  return candidates(scene, mode, items, pending, opts).filter((i) => !matchesType(i, scene, opts.ext));
}

/** 应用自己在这里把它藏起来了（扫描时问过它的组件） */
export const appHidden = (i: Pick<MenuItem, 'hiddenIn'>, scene: Scene) => !!i.hiddenIn?.includes(scene);

/** 开着、也对这种文件出现，但应用自己藏起来了、这次预览里看不到的项 */
export function hiddenByApp(scene: Scene, mode: PreviewMode, items: MenuItem[], pending: Record<string, boolean>, opts: PreviewOpts) {
  return candidates(scene, mode, items, pending, opts).filter((i) => matchesType(i, scene, opts.ext) && appHidden(i, scene));
}

/** folder：系统自己的文件夹图标，“新建”里的“文件夹”用；没有就用线条图标。desktop：桌面现在的“查看”设置 */
type IconOpts = {
  guess: (i: MenuItem) => IconName;
  icon: (i: MenuItem) => string | null;
  folder?: string | null;
  desktop?: DesktopView | null;
  /** “打开”那一行的图标，按位置（ScanResult.openIcons） */
  open?: Partial<Record<Scene, string | null>> | null;
};

/** Shell 扩展单独问出来的子菜单。各个位置的内容差不多，有哪个用哪个 */
const knownChildren = (i: MenuItem) => Object.values(i.menuRows ?? {}).flatMap((rows) => rows ?? []).find((r) => r.children?.length)?.children;

/** 不知道菜单里真正的文字时，名字是拼出来的“元宝 右键扩展”，菜单里不会有这样的字：只写软件名 */
function menuLabel({ name, source }: Pick<MenuItem, 'name' | 'source'>) {
  return name === `${source.name} 右键扩展` || name === `${source.name} context menu` ? source.name : name;
}

/** 打包扩展在这个位置上的文字。同一个组件右键不同的东西时可以是不同的命令 */
export const titleAt = (i: Pick<MenuItem, 'name' | 'source' | 'titles'>, scene: Scene) => i.titles?.[scene] ?? menuLabel(i);

/** 应用加进 Win11 菜单的一行 */
const appRow = (i: MenuItem, scene: Scene, pending: Record<string, boolean>, opts: IconOpts) => ({ ...itemRow(i, pending, opts), label: titleAt(i, scene) });

function itemRow(i: MenuItem, pending: Record<string, boolean>, opts: IconOpts): Extract<PreviewRow, { type: 'item' }> {
  // 刚开启、还没应用的项也要高亮，所以 changed 只看 pending；刚关掉的项不会出现在菜单里
  return { type: 'item', key: `it:${i.id}`, label: menuLabel(i), hint: i.submenu ? '›' : undefined, icon: opts.guess(i), img: opts.icon(i), item: i, changed: i.id in pending, children: knownChildren(i) };
}

/** 去掉相邻的分隔线和首尾分隔线 */
function tidy(rows: PreviewRow[]) {
  return rows.filter((r, idx, arr) => {
    if (r.type !== 'sep') return true;
    const prev = arr[idx - 1];
    return idx > 0 && idx < arr.length - 1 && prev?.type !== 'sep';
  });
}

const zh = new Intl.Collator('zh-CN', { numeric: true });
const startsHan = (s: string) => Number(/^\p{Script=Han}/u.test(s));
/** 和资源管理器一样：英文开头的排在中文前面，中文按拼音 */
export const menuOrder = (a: string, b: string) => startsHan(a) - startsHan(b) || zh.compare(a, b);

/** “新建”里一项对应的扩展名（id 是 new:.docx 这样） */
const newExt = (i: MenuItem) => (i.id.startsWith('new:') ? i.id.slice(4) : i.name.toLowerCase());
const byExt = (a: MenuItem, b: MenuItem) => (newExt(a) < newExt(b) ? -1 : newExt(a) > newExt(b) ? 1 : 0);

/**
 * “发送到”按名字排。
 * “新建”和资源管理器一样：最上面是文件夹和快捷方式，其余按扩展名排（.bmp、.docx、.pptx、.txt…）；
 * 经典菜单里快捷方式下面有条分隔线，Win11 新菜单里没有。“库”只在“库”文件夹里才出现，桌面和普通文件夹里没有
 */
function submenuPreview(scene: Scene, mode: PreviewMode, items: MenuItem[], pending: Record<string, boolean>, opts: IconOpts): PreviewRow[] {
  const on = items.filter((i) => i.scenes.includes(scene) && (i.id in pending ? pending[i.id] : i.enabled));
  if (scene === 'sendTo') return on.sort((a, b) => menuOrder(a.name, b.name)).map((i) => itemRow(i, pending, opts));
  const shown = on.filter((i) => i.id !== 'new:.library-ms');
  const shortcut = shown.filter((i) => i.id === 'new:.lnk');
  const rest = shown.filter((i) => i.id !== 'new:.lnk').sort(byExt);
  const folder: PreviewRow = { type: 'item', key: 'sys:folder', label: t('文件夹#new'), icon: 'folder', img: opts.folder ?? null };
  return tidy([
    folder,
    ...shortcut.map((i) => itemRow(i, pending, opts)),
    ...(mode === 'classic' ? [sep('b1')] : []),
    ...rest.map((i) => itemRow(i, pending, opts)),
  ]);
}

/**
 * 生成预览菜单。
 * mode = modern：Win11 一级菜单，只放打包扩展；
 * mode = classic：经典菜单。opts.win11 为 true 时是“显示更多选项”那一页，只放经典扩展；
 * 为 false（Win10，或 Win11 默认显示经典菜单）时打包扩展也在这里。
 * opts.ext：示例文件的扩展名，只对部分文件类型出现的项按它过滤。
 */
export function buildPreview(
  scene: Scene,
  mode: PreviewMode,
  items: MenuItem[],
  pending: Record<string, boolean>,
  opts: PreviewOpts & IconOpts,
): PreviewRow[] {
  if (isSubmenuScene(scene)) return submenuPreview(scene, mode, items, pending, opts);
  const visible = candidates(scene, mode, items, pending, opts).filter((i) => matchesType(i, scene, opts.ext) && !appHidden(i, scene));
  if (mode === 'modern') {
    const on = (i: MenuItem) => (i.id in pending ? pending[i.id] : i.enabled);
    // BitLocker 登记了好几条，显示哪条要看磁盘现在的状态：照 Windows 生成的经典菜单里有的来
    const applies = (i: MenuItem) => !isBitLocker(i) || i.id in pending || !!opts.classic?.[scene]?.some((r) => r.item === i.id && !r.extended);
    const extra = items.filter((i) => alsoInWin11Menu(i) && inScene(i, scene) && !i.extended && on(i) && matchesType(i, scene, opts.ext) && applies(i));
    const shareItem = !opts.newMenu && (scene === 'file' || scene === 'image') && opts.build >= LABELED_BUILD ? items.find((i) => i.id === SHARE_WITH && inScene(i, scene) && on(i)) : undefined;
    const share: PreviewRow | null = shareItem ? { ...itemRow(shareItem, pending, opts), label: t('共享对象'), hint: '›', icon: 'share', native: 'share', img: null } : null;
    const system = modernSystem(scene, opts, extra.map((i) => ({ ...itemRow(i, pending, opts), native: isBitLocker(i) ? 'bitlocker' : 'favorite' })), share);
    const apps = visible.map((i) => appRow(i, scene, pending, opts));
    if (opts.newMenu) {
      const folded: PreviewRow[] = apps.length ? [{ type: 'item', key: 'sys:apps', label: t('应用扩展'), icon: 'stack', native: 'apps', hint: '›', nested: apps }] : [];
      return tidy([...system, sep('apps'), ...folded, sep('more'), sys('customize', t('自定义菜单'), 'settings')]);
    }
    return tidy([...system, sep('apps'), ...apps, sep('more'), sys('more', t('显示更多选项'), 'showMore', opts.build >= LABELED_BUILD ? undefined : 'Shift+F10')]);
  }
  const generated = opts.classic?.[scene];
  if (generated?.length) return fromWindows(scene, generated, items, pending, opts);
  const sk = classicSkeleton(scene);
  return tidy([...sk.before, ...visible.map((i) => itemRow(i, pending, opts)), ...sk.after]);
}

/** 打包扩展登记在哪种类型上时，它的静态命令在注册表里的位置（资源管理器把打包扩展排在同一类型的静态命令前面） */
const VERB_CLASS: Partial<Record<Scene, string>> = { file: '\\*\\shell\\', image: '\\*\\shell\\', folder: '\\Directory\\shell\\', background: '\\Directory\\Background\\shell\\', drive: '\\Drive\\shell\\' };

/**
 * 照扫描时 Windows 生成的经典菜单画：文字、顺序、分隔线都是真的。
 * 在这之上按还没应用的改动增减，再补上 Windows 生成不出来的几种：
 * - 打包扩展：文件夹、空白处、磁盘的经典菜单里，资源管理器自己把它们加在同类型的静态命令前面；
 *   问它显不显示时出错的不加（比如文件夹上的 Bandizip）
 * - 没赶上的打包扩展：它们由 Windows 在后台加载，生成菜单时偶尔还没来，资源管理器里是有的
 * - 不在资源管理器里就不干活的 Shell 扩展（Defender、夸克）：用注册表里的名字，放在第三方扩展那一段的末尾
 * - 扫描时关着、现在要打开的项：Shell 扩展用它单独加的行，静态命令用注册表里的名字
 * 空白处（桌面）前面补上资源管理器自己加的“查看”“排序方式”“刷新”，生成的菜单里没有它们
 */
function fromWindows(scene: Scene, generated: ClassicRow[], items: MenuItem[], pending: Record<string, boolean>, opts: PreviewOpts & IconOpts): PreviewRow[] {
  const byId = new Map(items.map((i) => [i.id, i]));
  const on = (i: MenuItem) => (i.id in pending ? pending[i.id] : i.enabled);
  const background = scene === 'background';
  const rows: PreviewRow[] = [];
  const seen = new Set<string>();
  const drawn = new Set(generated.map((r) => r.item));
  const off = opts.classicOff ? new Set(opts.classicOff) : null;
  const turnedOn = (i: MenuItem) => (off ? off.has(i.id) : !i.enabled) && on(i);
  const fileLike = scene === 'file' || scene === 'image';
  const here = (i: MenuItem) => inScene(i, scene) && matchesType(i, scene, opts.ext) && !appHidden(i, scene) && (!i.extended || opts.shift);
  /**
   * 有的软件新旧两种扩展都登记了，自己只让一个出现（Notepad++）。另一个的样子：同一个软件、同样的文字，
   * 生成菜单时开着、也该在这里出现，菜单里却没有它那一行。Shell 扩展和文件夹上的打包扩展不算，它们本来就另外补上
   */
  const twinsOf = (i: MenuItem, label: string) =>
    i.source.system
      ? []
      : items.filter((o) => o.id !== i.id && o.source.id === i.source.id && !drawn.has(o.id) && on(o) && !turnedOn(o) && here(o) && (o.kind === 'staticVerb' || (o.kind === 'packaged' && fileLike && !o.stateFailed)) && plainLabel(o.name) === plainLabel(label));
  // 读到了图标的菜单：每一行照着画，没有图标的就空着；扩展自己画的读不到，用软件的
  const real = generated.some((r) => r.icon);
  const picture = (r: ClassicRow, i?: MenuItem) => (r.icon ? { img: r.icon } : real && !r.drawn ? { img: null, icon: undefined } : i ? {} : { img: null });
  generated.forEach((r, n) => {
    if (r.sep) {
      rows.push(sep(`w${n}`));
      return;
    }
    const i = r.item ? byId.get(r.item) : undefined;
    if (r.item) seen.add(r.item);
    if (r.extended && !opts.shift) return;
    if (!i) {
      rows.push({ type: 'item', key: `win:${n}`, label: r.label ?? '', hint: r.submenu ? '›' : undefined, children: r.children, ...picture(r) });
      return;
    }
    const twins = twinsOf(i, r.label ?? i.name);
    const shown = on(i) ? i : twins[0];
    if (shown) rows.push({ ...itemRow(shown, pending, opts), key: `it:${shown.id}:${n}`, label: r.label ?? i.name, hint: r.submenu ? '›' : undefined, children: r.children, ...picture(r, shown), twins: twins.filter((o) => o !== shown) });
  });

  // 生成菜单时关着、现在打开的项（没应用前 Windows 当然生成不出来；刚应用完、新菜单还没生成好时也是）
  const wanted = items.filter((i) => here(i) && !seen.has(i.id) && on(i));
  const add = (i: MenuItem): PreviewRow[] => {
    // 静态命令只有一行，文字就是它的名字，图标在它自己身上
    const own = i.kind === 'staticVerb' ? undefined : i.menuRows?.[scene]?.filter((r) => !r.sep);
    if (own?.length) return own.map((r, n) => ({ ...itemRow(i, pending, opts), key: `it:${i.id}:+${n}`, label: r.label ?? i.name, hint: r.submenu ? '›' : undefined, children: r.children, ...picture(r, i) }));
    const row = itemRow(i, pending, opts);
    // 静态命令没写 Icon 时，菜单里就是空着的
    return [real && i.kind === 'staticVerb' && !row.img ? { ...row, icon: undefined } : row];
  };
  const kindOf = (r: PreviewRow) => (r.type === 'item' ? r.item?.kind : undefined);
  const isThirdPartyHandler = (r: PreviewRow) => r.type === 'item' && r.item?.kind === 'shellEx' && !r.item.source.system;
  const insertAt = (at: number, extra: PreviewRow[]) => rows.splice(Math.max(0, Math.min(at, rows.length)), 0, ...extra);
  /** 第一段（第一条分隔线之前）的末尾 */
  const firstBlockEnd = () => {
    const k = rows.findIndex((r) => r.type === 'sep');
    return k < 0 ? rows.length : k;
  };

  // 静态命令：只补扫描时关着、现在打开的，放在最后一条静态命令后面
  const verbs = wanted.filter((i) => i.kind === 'staticVerb' && turnedOn(i));
  if (verbs.length) {
    const last = rows.map(kindOf).lastIndexOf('staticVerb');
    insertAt(last < 0 ? firstBlockEnd() : last + 1, verbs.flatMap(add));
  }

  // Shell 扩展：生成的菜单里没有它，又不是 Windows 说这里不出现的。放在第三方扩展那一段的末尾
  const handlers = wanted.filter((i) => i.kind === 'shellEx' && (turnedOn(i) || !i.source.system));
  if (handlers.length) {
    const first = rows.findIndex(isThirdPartyHandler);
    let end = first;
    while (end >= 0 && end < rows.length && rows[end].type === 'item') end++;
    insertAt(first < 0 ? firstBlockEnd() : end, handlers.flatMap(add));
  }

  // 打包扩展
  // 同一个软件的旧扩展已经占了这一行时，新的来了也是替掉它，不会多一行（Notepad++）
  const taken = (i: MenuItem) => rows.some((r) => r.type === 'item' && r.item && r.item.source.id === i.source.id && plainLabel(r.label) === plainLabel(titleAt(i, scene)));
  const packaged = wanted.filter((i) => i.kind === 'packaged' && !i.stateFailed && (fileLike || opts.win11) && !taken(i));
  if (packaged.length) {
    // 文件夹上的顺序没有规律可循：在文件的菜单里出现过的照那里的先后，没出现过的排在前面
    const fileOrder = (opts.classic?.file ?? []).map((r) => r.item);
    const rank = (i: MenuItem) => fileOrder.indexOf(i.id);
    const sorted = [...packaged].sort((a, b) => rank(a) - rank(b) || menuOrder(a.name, b.name));
    const cls = VERB_CLASS[scene];
    const last = rows.map(kindOf).lastIndexOf('packaged');
    let at = fileLike && last >= 0 ? last + 1 : cls ? rows.findIndex((r) => r.type === 'item' && r.item?.kind === 'staticVerb' && r.item.locations.some((l) => l.includes(cls))) : -1;
    if (at < 0) {
      // 没有同类型的静态命令：跟在别的打包扩展或最后一条静态命令后面，都没有就放在“打开”下面
      const kinds = rows.map(kindOf);
      const p = Math.max(kinds.lastIndexOf('packaged'), kinds.lastIndexOf('staticVerb'));
      at = p >= 0 ? p + 1 : Math.min(1, firstBlockEnd());
    }
    insertAt(at, sorted.map((i) => appRow(i, scene, pending, opts)));
  }

  return tidy(background ? [...classicSkeleton(scene).before, ...rows] : rows);
}

/** Windows 刚装好时桌面的样子，读不到现在的设置时用 */
const DESKTOP: DesktopView = { iconSize: 48, autoArrange: false, snapToGrid: true, showIcons: true };

/** 桌面的“查看”。勾着哪几项照现在的设置；Win11 菜单里带图标和快捷键，经典菜单里没有 */
function viewRows(mode: PreviewMode, d: DesktopView): PreviewRow[] {
  const row = (key: string, label: string, icon: IconName, mark: 'dot' | 'check', on: boolean, hint?: string): PreviewRow => ({
    type: 'item',
    key: `sys:${key}`,
    label,
    ...(mode === 'modern' && { icon, native: key, hint }),
    mark: on ? mark : 'off',
  });
  return [
    row('large', t('大图标'), 'iconsLarge', 'dot', d.iconSize === 96, 'Ctrl+Shift+2'),
    row('medium', t('中等图标'), 'iconsMedium', 'dot', d.iconSize === 48, 'Ctrl+Shift+3'),
    row('small', t('小图标'), 'grid', 'dot', d.iconSize === 32, 'Ctrl+Shift+4'),
    sep('v'),
    row('autoArrange', t('自动排列图标'), 'autoArrange', 'check', d.autoArrange),
    row('snapGrid', t('将图标与网格对齐'), 'snapGrid', 'check', d.snapToGrid),
    sep('w'),
    row('desktopIcons', t('显示桌面图标'), 'desktopIcons', 'check', d.showIcons),
  ];
}

/** “排序方式”和 24H2 起“压缩到…”里的内容，每台电脑上都一样 */
const FIXED: Record<string, () => PreviewRow[]> = {
  'sys:sort': () => [sys('s1', t('名称')), sys('s2', t('大小')), sys('s3', t('项目类型')), sys('s4', t('修改日期'))],
  'sys:zip': () => [sys('z1', t('ZIP 文件')), sys('z2', t('7z 文件')), sys('z3', t('TAR 文件')), sep('z'), sys('z4', t('其他选项'))],
};

/** Windows 生成的菜单里，“新建”“发送到”只有一行文字，按文字认 */
const NEW_LABEL = /^(新建|New)(\b|\(|$)/;
const SEND_LABEL = /^(发送到|Send to)(\b|\(|$)/;

const some = (rows: PreviewRow[]) => (rows.length ? rows : null);

/**
 * 菜单里这一行展开后的子菜单；没有子菜单，或者不知道里面有什么时为 null（不猜）。
 * “新建”“发送到”里的项和列表里的是同一批，所以在子菜单里也能直接关。
 */
export function childRows(row: PreviewRow, mode: PreviewMode, items: MenuItem[], pending: Record<string, boolean>, opts: IconOpts): PreviewRow[] | null {
  if (row.type !== 'item' || row.hint !== '›') return null;
  if (row.nested) return row.nested;
  const system = !row.item;
  if (system && (row.key === 'sys:new' || NEW_LABEL.test(row.label))) return some(submenuPreview('new', mode, items, pending, opts));
  if (system && (row.key === 'sys:sendto' || SEND_LABEL.test(row.label))) return some(submenuPreview('sendTo', mode, items, pending, opts));
  if (row.key === 'sys:view') return viewRows(mode, opts.desktop ?? DESKTOP);
  if (FIXED[row.key]) return FIXED[row.key]();
  const known = (row.children ?? []).map((r, n): PreviewRow => (r.sep ? sep(`c${n}`) : { type: 'item', key: `sub:${n}`, label: r.label ?? '', img: r.icon, hint: r.submenu ? '›' : undefined }));
  return some(known);
}

/** 这一行，或收在它子菜单里的行，是不是这一项 */
export const holds = (row: PreviewRow, id: string): boolean => row.type === 'item' && (row.item?.id === id || !!row.nested?.some((r) => holds(r, id)));

/** 菜单里有哪些项，子菜单里能开关的也算。一行可能是好几项合成的 */
export const idsIn = (rows: PreviewRow[]): Set<string> =>
  new Set(rows.flatMap((r) => (r.type === 'item' ? [...(r.item ? [r.item, ...(r.twins ?? [])].map((i) => i.id) : []), ...idsIn(r.nested ?? [])] : [])));

/** 菜单一共几行，子菜单里能开关的也算，关掉一项时才看得出少了一行 */
export const countRows = (rows: PreviewRow[]): number => rows.reduce((n, r) => n + (r.type === 'item' ? 1 + countRows(r.nested ?? []) : 0), 0);

/** 子菜单摆在哪，坐标从主菜单左上角算起 */
export interface Flyout {
  x: number;
  y: number;
  /** 从哪个角弹出来 */
  origin: string;
}

/**
 * 右边放得下就和 Windows 一样贴在右边，第一行对齐；
 * 放不下时垂在这一行下面（下面不够就在上面），尽量靠右，主菜单里的图标和字还看得见。
 * 这一行自己始终露着，鼠标不会一下子落到子菜单上。
 * view：画布露出来的范围；row：这一行的上边和高度；menuW：主菜单的宽度
 */
export function placeFlyout(view: { left: number; right: number; top: number; bottom: number }, row: { y: number; height: number }, menuW: number, sub: { w: number; h: number }, gap = 8): Flyout {
  const lift = (y: number) => Math.max(view.top + gap, Math.min(y, view.bottom - gap - sub.h));
  const beside = menuW - 5;
  if (beside + sub.w + gap <= view.right) return { x: beside, y: lift(row.y - 6), origin: 'left top' };
  const x = Math.max(view.left + gap, view.right - gap - sub.w);
  const below = row.y + row.height + 3;
  const above = row.y - 3 - sub.h;
  if (below + sub.h + gap <= view.bottom || above < view.top + gap) return { x, y: below, origin: 'left top' };
  return { x, y: above, origin: 'left bottom' };
}
