import type { IconName } from './icons';
import type { ItemKind, MenuItem, Page, Scene } from './types';
import { getLang, t, tr } from './i18n';

export interface SceneMeta {
  id: Scene;
  label: string;
  title: string;
  icon: IconName;
  sample: string;
  /** 子菜单里的位置（新建、发送到）：没有一级菜单和“显示更多选项”之分 */
  submenu?: boolean;
  /** 列表标题下的说明 */
  note?: string;
}

export const SCENES: SceneMeta[] = [
  { id: 'file', label: t('文件'), title: t('右键文件时'), icon: 'file', sample: t('报告.docx') },
  { id: 'folder', label: t('文件夹'), title: t('右键文件夹时'), icon: 'folder', sample: t('项目') },
  { id: 'background', label: t('桌面与空白处'), title: t('右键桌面或文件夹空白处时'), icon: 'desktop', sample: t('桌面') },
  { id: 'image', label: t('图片'), title: t('右键图片时'), icon: 'image', sample: t('截图.png'), note: t('对所有文件都出现的项也在这里，和真的右键图片一样。关掉它们，右键别的文件时也不会再出现。') },
  { id: 'drive', label: t('驱动器'), title: t('右键磁盘时'), icon: 'drive', sample: 'D:' },
  { id: 'new', label: t('新建'), title: t('“新建”菜单'), icon: 'newFile', sample: t('桌面'), submenu: true, note: t('右键空白处时“新建”里能新建的文件类型。关闭后不会删除，随时可以恢复。') },
  {
    id: 'sendTo',
    label: t('发送到'),
    title: t('“发送到”菜单'),
    icon: 'send',
    sample: t('报告.docx'),
    submenu: true,
    note: t('右键文件时“发送到”里的目标，来自你的“发送到”文件夹。关闭只是把文件设为隐藏，随时可以恢复。'),
  },
];

/** 图片文件常见的扩展名。右键图片时，所有文件都有的项也会出现 */
const IMAGE_EXTS = ['.png', '.jpg', '.jpeg', '.gif', '.bmp', '.webp', '.heic', '.tif', '.tiff', '.avif', '.ico'];

/** 右键这个位置时会不会遇到这一项。图片页也包括对所有文件出现的项，和真的右键图片一样 */
export function inScene(item: Pick<MenuItem, 'scenes' | 'fileTypes'>, scene: Scene) {
  if (item.scenes.includes(scene)) return true;
  return scene === 'image' && item.scenes.includes('file') && (!item.fileTypes.length || item.fileTypes.some((e) => IMAGE_EXTS.includes(e)));
}

export const inPage = (item: Pick<MenuItem, 'scenes' | 'fileTypes'>, page: Page) => page === 'all' || inScene(item, page);

export const isSubmenu = (s: Scene) => SCENES.find((x) => x.id === s)?.submenu ?? false;

export const sceneLabel = (s: Scene) => SCENES.find((x) => x.id === s)?.label ?? s;

export function scenesText(scenes: Scene[]) {
  return SCENES.filter((s) => scenes.includes(s.id))
    .map((s) => s.label)
    .join(' · ');
}

export function kindText(item: Pick<MenuItem, 'kind' | 'submenu' | 'extended' | 'locked'>) {
  const base: Record<ItemKind, string> = {
    packaged: t('Win11 新菜单 · 打包扩展'),
    shellEx: t('经典 Shell 扩展'),
    staticVerb: t('经典静态命令'),
    shellNew: t('新建文件模板'),
    sendTo: t('发送到目标'),
  };
  let s = base[item.kind];
  if (item.submenu) s += t(' · 子菜单');
  if (item.extended) s += t(' · 按住 Shift 才显示');
  if (item.locked) s += t(' · 应用自带，无法单独关闭');
  return s;
}

/** 文件、文件夹、驱动器 */
export function scenesList(scenes: Scene[]) {
  return SCENES.filter((s) => scenes.includes(s.id))
    .map((s) => s.label)
    .join(t('、'));
}

/** 只对部分文件类型出现时的说明：仅 .txt、.log 等 4 种文件 */
export function typesText(types: string[] | undefined) {
  if (!types?.length) return '';
  const shown = types.slice(0, 2).join(t('、'));
  return types.length > 2 ? t('仅 {types} 等 {n} 种文件', { types: shown, n: types.length }) : t('仅 {types} 文件', { types: shown });
}

/**
 * “全部软件”页里写在右边的：出现在哪些地方，只对部分文件类型出现的直接写出是哪些。
 * 写了类型就不用再写“文件”；只对图片出现的还写着“图片”，不然看不出是哪一页的
 */
export function whereText(scenes: Scene[], types: string[] | undefined) {
  const only = typesText(types);
  const rest = only ? scenes.filter((s) => s !== 'file' && !(s === 'image' && scenes.includes('file'))) : scenes;
  return [scenesList(rest), only].filter(Boolean).join(' · ');
}

/** 按这些字能找到一项：名字、软件、发布者、文件类型。顶部的搜索和列表里的筛选用同一份，免得一边找得到、另一边找不到 */
export function wordsOf(item: Pick<MenuItem, 'name' | 'rawName' | 'titles' | 'source' | 'detail' | 'fileTypes'>) {
  return [item.name, item.rawName ?? '', ...Object.values(item.titles ?? {}), item.source.name, tr(item.source.name), item.source.publisher, item.detail, ...item.fileTypes];
}

/** 正在找的文件类型排到最前面：只写得下两种，要写出找到它的原因 */
export function typesFirst(types: string[], query: string) {
  const words = query.toLowerCase().split(/\s+/).filter((w) => w.startsWith('.'));
  const hit = (e: string) => words.some((w) => e.toLowerCase().startsWith(w));
  return words.length ? [...types.filter(hit), ...types.filter((e) => !hit(e))] : types;
}

/** 文件类型的简写，写在同名项后面：.zip / .7z、.gz / .7z 等 4 种 */
function typesShort(types: string[]) {
  if (types.length <= 2) return types.join(t('、'));
  return t('{types} 等 {n} 种', { types: types[0], n: types.length });
}

const baseName = (p: string) => p.split(/[\\/]/).pop() ?? p;

/**
 * 同一组里名字相同的项，各给一句写在名字后面的区别：先看对哪些文件出现，
 * 再看是哪种菜单项、是不是要按住 Shift，最后看背后的程序文件。分不出来的不写。
 */
export function twinHints(items: Pick<MenuItem, 'id' | 'name' | 'kind' | 'extended' | 'fileTypes' | 'file' | 'detail'>[]) {
  const hints = new Map<string, string>();
  const byName = new Map<string, typeof items>();
  for (const it of items) {
    const k = it.name.trim().toLowerCase();
    byName.set(k, [...(byName.get(k) ?? []), it]);
  }
  const kindShort: Record<ItemKind, string> = {
    packaged: t('Win11 新菜单'),
    shellEx: t('Shell 扩展'),
    staticVerb: t('静态命令'),
    shellNew: t('新建文件模板'),
    sendTo: t('发送到目标'),
  };
  // 新旧两份各登记了一个时，只要说清在哪个菜单里，不用讲它在技术上是什么
  const layerShort = (it: (typeof items)[number]) => (it.kind === 'packaged' ? t('Win11 新菜单') : it.kind === 'shellEx' || it.kind === 'staticVerb' ? t('经典菜单') : kindShort[it.kind]);
  const ways: ((it: (typeof items)[number]) => string)[] = [
    (it) => (it.fileTypes.length ? typesShort(it.fileTypes) : t('所有文件')),
    layerShort,
    (it) => kindShort[it.kind],
    (it) => (it.extended ? t('按住 Shift') : t('直接显示')),
    (it) => baseName(it.file || it.detail || ''),
  ];
  for (const twins of byName.values()) {
    if (twins.length < 2) continue;
    const way = ways.find((w) => new Set(twins.map(w)).size === twins.length);
    if (!way) continue;
    for (const it of twins) {
      const h = way(it);
      if (h) hints.set(it.id, h);
    }
  }
  return hints;
}

/** 右键时等这么久（毫秒）人就能感觉到卡顿 */
export const SLOW_MS = 100;

/** 240 毫秒 / 1.2 秒。只是让人有个数，不用太精确 */
export function costText(ms: number) {
  if (ms >= 950) return t('{n} 秒', { n: (ms / 1000).toFixed(1).replace(/\.0$/, '') });
  return t('{n} 毫秒', { n: ms >= 100 ? Math.round(ms / 10) * 10 : Math.max(1, Math.round(ms)) });
}

const pad = (n: number) => String(n).padStart(2, '0');

/** 18:20 */
export function clock(ms: number) {
  const d = new Date(ms);
  return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/** 今天 / 昨天 / 12 月 10 日 */
export function dayText(ms: number, now = Date.now()) {
  const d = new Date(ms);
  const today = new Date(now);
  today.setHours(0, 0, 0, 0);
  // 用日期减一天，不用减 24 小时：换夏令时那天只有 23 小时
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  if (ms >= today.getTime()) return t('今天');
  if (ms >= yesterday.getTime()) return t('昨天');
  if (getLang() === 'en') return d.toLocaleDateString('en-US', d.getFullYear() === today.getFullYear() ? { month: 'short', day: 'numeric' } : { year: 'numeric', month: 'short', day: 'numeric' });
  if (d.getFullYear() === today.getFullYear()) return `${d.getMonth() + 1} 月 ${d.getDate()} 日`;
  return `${d.getFullYear()} 年 ${d.getMonth() + 1} 月 ${d.getDate()} 日`;
}

/** 今天 18:20 / 昨天 22:05 / 12 月 10 日 */
export function relTime(ms: number, now = Date.now()) {
  const today = new Date(now);
  today.setHours(0, 0, 0, 0);
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  if (ms >= today.getTime()) return t('今天 {time}', { time: clock(ms) });
  if (ms >= yesterday.getTime()) return t('昨天 {time}', { time: clock(ms) });
  return dayText(ms, now);
}

/** 字母标记的底色：同一个名字总是同一个颜色 */
const MARK_COLORS = ['#4B5563', '#2563EB', '#7C3AED', '#B45309', '#0F766E', '#C2410C', '#4D7C0F', '#BE185D', '#0369A1'];
export function markColor(name: string) {
  let h = 0;
  for (const ch of name) h = (h * 31 + ch.codePointAt(0)!) >>> 0;
  return MARK_COLORS[h % MARK_COLORS.length];
}

export function markText(name: string) {
  const clean = name.replace(/[^\p{L}\p{N}\s-]/gu, '').trim();
  const words = clean.split(/[\s-]+/).filter(Boolean);
  if (!words.length) return '?';
  if (/^\p{Script=Han}/u.test(words[0])) return words[0].slice(0, 1);
  if (words.length === 1) {
    const caps = words[0].match(/\p{Lu}/gu);
    if (caps && caps.length >= 2) return caps.slice(0, 2).join('');
    return words[0].slice(0, 2).replace(/^./, (c) => c.toUpperCase());
  }
  return (words[0][0] + words[1][0]).toUpperCase();
}
