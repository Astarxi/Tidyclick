import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { itemIcon } from '../../components/Tiles';
import type { ClassicRow, DesktopView, MenuItem, Scene } from '../../lib/types';
import { buildPreview, childRows, countRows, extendedItems, hiddenByApp, hiddenByType, holds, idsIn, matchesType, placeFlyout, quickBar, sampleExt, SHARE_WITH, type PreviewMode, type PreviewOpts, type PreviewRow } from './previewModel';

const src = { id: 'app', name: 'App', publisher: 'Example', system: false };

function item(id: string, over: Partial<MenuItem> = {}): MenuItem {
  return {
    id,
    name: id,
    kind: 'shellEx',
    layer: 'classic',
    scenes: ['file'],
    enabled: true,
    source: src,
    submenu: false,
    extended: false,
    needsRestart: false,
    needsAdmin: false,
    detail: '',
    locations: [],
    fileTypes: [],
    ...over,
  };
}

const modern = item('modern', { kind: 'packaged', layer: 'modern' });
const classic = item('classic');
const notepad = item('notepad', { kind: 'packaged', layer: 'modern', fileTypes: ['.txt', '.log'] });
const hiddenVerb = item('shift', { kind: 'staticVerb', extended: true });
const off = item('off', { enabled: false });
const ITEMS = [modern, classic, notepad, hiddenVerb, off];

const win11: PreviewOpts = { win11: true, shift: false, ext: '.docx', build: 26200 };
const build = (mode: PreviewMode, opts: PreviewOpts, pending: Record<string, boolean> = {}) =>
  buildPreview('file', mode, ITEMS, pending, { ...opts, guess: () => 'window', icon: () => null });
const ids = (rows: ReturnType<typeof build>) => rows.flatMap((r) => (r.type === 'item' && r.item ? [r.item.id] : []));

describe('preview model', () => {
  it('puts packaged items in the Win11 menu and classic ones behind "show more options"', () => {
    expect(ids(build('modern', win11))).toEqual(['modern']);
    expect(ids(build('classic', win11))).toEqual(['classic']);
  });

  it('puts packaged items in the classic menu on Win10 or when the classic menu is the default', () => {
    expect(ids(build('classic', { ...win11, win11: false }))).toEqual(['modern', 'classic']);
  });

  it('only shows items registered for the sample file type', () => {
    expect(ids(build('modern', { ...win11, ext: '.txt' }))).toEqual(['modern', 'notepad']);
    expect(hiddenByType('file', 'modern', ITEMS, {}, win11).map((i) => i.id)).toEqual(['notepad']);
    expect(matchesType(notepad, 'folder', '')).toBe(true);
    expect(sampleExt('报告.DOCX')).toBe('.docx');
    expect(sampleExt('项目')).toBe('');
  });

  it('shows Shift-only commands only while Shift is held', () => {
    expect(ids(build('classic', { ...win11, shift: true }))).toEqual(['classic', 'shift']);
    expect(extendedItems('file', ITEMS, {}).map((i) => i.id)).toEqual(['shift']);
    expect(extendedItems('file', ITEMS, { shift: false })).toEqual([]);
  });

  it('reflects pending toggles and marks them as changed', () => {
    const rows = build('classic', win11, { off: true, classic: false });
    expect(ids(rows)).toEqual(['off']);
    const row = rows.find((r) => r.type === 'item' && r.item?.id === 'off');
    expect(row?.type === 'item' && row.changed).toBe(true);
  });

  it('previews the New submenu like Explorer: folder and shortcut first, then by extension, no library', () => {
    const n = (id: string, name: string, enabled = true) => item(id, { kind: 'shellNew', scenes: ['new'], name, enabled });
    const items = [
      n('new:.txt', '文本文档'),
      n('new:.lnk', '快捷方式'),
      n('new:.library-ms', '库'),
      n('new:.bmp', 'BMP 图像', false),
      n('new:.xlsx', 'Microsoft Excel 工作表'),
      n('new:.docx', 'Microsoft Word 文档'),
      n('new:.zip', 'ZIP 压缩文件'),
    ];
    const labels = (mode: 'modern' | 'classic') =>
      buildPreview('new', mode, items, { 'new:.bmp': true }, { ...win11, guess: () => 'window', icon: () => null }).map((r) => (r.type === 'item' ? r.label : '—'));
    const order = ['BMP 图像', 'Microsoft Word 文档', '文本文档', 'Microsoft Excel 工作表', 'ZIP 压缩文件'];
    expect(labels('modern')).toEqual(['文件夹', '快捷方式', ...order]);
    expect(labels('classic')).toEqual(['文件夹', '快捷方式', '—', ...order]);
    expect(hiddenByType('new', 'modern', items, {}, win11)).toEqual([]);
  });

  it('never starts, ends or doubles up on separators', () => {
    for (const mode of ['modern', 'classic'] as const) {
      const rows = build(mode, win11, { modern: false, classic: false });
      expect(rows[0].type).not.toBe('sep');
      expect(rows.at(-1)!.type).not.toBe('sep');
      rows.forEach((r, i) => i > 0 && r.type === 'sep' && expect(rows[i - 1].type).not.toBe('sep'));
    }
  });

  const labels = (rows: ReturnType<typeof build>) => rows.map((r) => (r.type === 'item' ? r.label : '—'));

  it('shows the desktop with its own commands, and an app with the text it has there', () => {
    const app = item('pkg:zip', { kind: 'packaged', layer: 'modern', scenes: ['file', 'background'], name: 'Bandizip', titles: { background: '新建文件夹' } });
    const at = (scene: 'file' | 'background') => labels(buildPreview(scene, 'modern', [app], {}, { ...win11, guess: () => 'window', icon: () => null }));
    expect(at('background')).toEqual(['查看', '排序方式', '刷新', '—', '新建', '—', '显示设置', '个性化', '—', '新建文件夹', '—', '显示更多选项']);
    expect(at('file')).toContain('Bandizip');
  });

  it('lists Windows\' own commands first in the Win11 menu, then the apps in a section of their own', () => {
    expect(labels(build('modern', win11))).toEqual(['打开', '打开方式', '压缩到…', '复制文件地址', '属性', '—', 'modern', '—', '显示更多选项']);
    expect(labels(build('modern', win11, { modern: false }))).toEqual(['打开', '打开方式', '压缩到…', '复制文件地址', '属性', '—', '显示更多选项']);
  });

  it('draws folders and drives like the real Win11 menu', () => {
    const at = (scene: 'folder' | 'drive') => labels(buildPreview(scene, 'modern', [], {}, { ...win11, ext: '', guess: () => 'window', icon: () => null }));
    expect(at('folder')).toEqual(['打开', '在新标签页中打开', '在新窗口中打开', '固定到快速访问', '固定到“开始”屏幕', '压缩到…', '复制文件地址', '属性', '—', '显示更多选项']);
    expect(at('drive')).toEqual(['打开', '在新标签页中打开', '在新窗口中打开', '格式化…', '固定到快速访问', '固定到“开始”屏幕', '属性', '—', '显示更多选项']);
    expect(quickBar('folder').map((q) => q.icon)).toEqual(['cut', 'copy', 'rename', 'delete']);
    expect(quickBar('drive').map((q) => q.icon)).toEqual(['copy', 'rename']);
    expect(quickBar('file').map((q) => q.icon)).toContain('share');
  });

  it('folds apps into “App extensions” in the November 2026 menu, where they can still be switched off', () => {
    const next = { ...win11, newMenu: true };
    const rows = build('modern', next);
    expect(labels(rows)).toEqual(['打开', '打开方式', '压缩到…', '复制文件地址', '属性', '—', '应用扩展', '—', '自定义菜单']);
    const apps = rows.find((r) => holds(r, 'modern'))!;
    expect(ids(childRows(apps, 'modern', ITEMS, {}, { guess: () => 'window', icon: () => null })!)).toEqual(['modern']);
    expect([...idsIn(rows)]).toEqual(['modern']);
    // 关掉里面唯一的一项，“应用扩展”这一行也就没有了
    const off = build('modern', next, { modern: false });
    expect(labels(off)).toEqual(['打开', '打开方式', '压缩到…', '复制文件地址', '属性', '—', '自定义菜单']);
    expect(countRows(rows) - countRows(off)).toBe(2);
    // 旋转、共享对象、AI 操作默认不在新菜单里
    const share = item(SHARE_WITH, { scenes: ['file'] });
    const image = buildPreview('image', 'modern', [share], {}, { ...next, ext: '.png', ai: true, guess: () => 'window', icon: () => null });
    expect(labels(image)).toEqual(['打开', '打开方式', '压缩到…', '设置为桌面背景', '复制文件地址', '属性', '—', '自定义菜单']);
  });

  it('names the compress command the way the Windows version does', () => {
    expect(labels(build('modern', { ...win11, build: 22631 }))).toContain('压缩为 ZIP 文件');
    expect(labels(build('modern', { ...win11, build: 26100 }))).toContain('压缩到…');
  });

  it('shows Add to Favorites in the Win11 menu too, and drops it from both menus once it is off', () => {
    const fav = item('verb:pintohomefile:c:\\windows\\system32\\windows.storage.dll', { kind: 'staticVerb', name: '添加到收藏夹' });
    const rows = (mode: PreviewMode, pending: Record<string, boolean> = {}) =>
      buildPreview('file', mode, [fav, modern], pending, { ...win11, guess: () => 'window', icon: () => null });
    expect(labels(rows('modern'))).toEqual(['打开', '打开方式', '添加到收藏夹', '压缩到…', '复制文件地址', '属性', '—', 'modern', '—', '显示更多选项']);
    expect(ids(rows('classic'))).toEqual([fav.id]);
    expect(labels(rows('modern', { [fav.id]: false }))).not.toContain('添加到收藏夹');
    expect(ids(rows('classic', { [fav.id]: false }))).toEqual([]);
  });

  it('leaves out items their app hides right now, but only where it hides them', () => {
    const pix = item('pix', { kind: 'packaged', layer: 'modern', hiddenIn: ['file'] });
    const at = (scene: 'file' | 'image', ext: string) =>
      ids(buildPreview(scene, 'modern', [pix, modern], {}, { ...win11, ext, guess: () => 'window', icon: () => null }));
    expect(at('file', '.docx')).toEqual(['modern']);
    expect(hiddenByApp('file', 'modern', [pix, modern], {}, win11).map((i) => i.id)).toEqual(['pix']);
    expect(at('image', '.png')).toEqual(['pix', 'modern']);
  });

  it('adds Windows\' own commands the way the real Win11 menu shows them', () => {
    const share = item(SHARE_WITH, { scenes: ['file', 'folder'], name: '授予访问权限' });
    const at = (scene: 'file' | 'image', ext: string, more: Partial<PreviewOpts> = {}, pending: Record<string, boolean> = {}) =>
      labels(buildPreview(scene, 'modern', [share], pending, { ...win11, ext, phone: ['file', 'image'], ai: true, ...more, guess: () => 'window', icon: () => null }));
    const tail = ['压缩到…', '复制文件地址', '属性', '—', '显示更多选项'];
    expect(at('image', '.png')).toEqual(['打开', '打开方式', 'AI 操作', '发送到我的手机', '共享对象', '设置为桌面背景', '向右旋转', '向左旋转', ...tail]);
    expect(at('file', '.docx')).toEqual(['打开', '打开方式', '发送到我的手机', '共享对象', ...tail]);
    // AI 操作只对 jpg、png；没有手机连接、关掉了“授予访问权限”、24H2 之前都不显示对应的项
    expect(at('image', '.bmp')).not.toContain('AI 操作');
    expect(at('file', '.docx', { phone: [] })).not.toContain('发送到我的手机');
    expect(at('file', '.docx', {}, { [SHARE_WITH]: false })).not.toContain('共享对象');
    expect(at('file', '.docx', { build: 22631 })).not.toContain('共享对象');
    expect(ids(buildPreview('file', 'classic', [share], {}, { ...win11, guess: () => 'window', icon: () => null }))).toEqual([SHARE_WITH]);
  });

  it('draws the classic menu Windows generated, then adds what Windows could not', () => {
    const win = { ...src, id: 'windows', name: 'Windows', system: true };
    const gui = item('verb:git_gui:x', { kind: 'staticVerb', scenes: ['folder'], locations: ['HKEY_LOCAL_MACHINE\\Software\\Classes\\Directory\\shell\\git_gui'] });
    const everything = item('verb:everything:x', { kind: 'staticVerb', scenes: ['folder'], locations: ['HKEY_LOCAL_MACHINE\\Software\\Classes\\Folder\\shell\\everything'] });
    const bdz = item('shellex:bdz', { scenes: ['folder'], name: 'BdzShell 右键扩展' });
    const defender = item('shellex:epp', { scenes: ['folder'], name: '使用 Microsoft Defender 扫描' });
    const baidu = item('shellex:baidu', { scenes: ['folder'], enabled: false, menuRows: { folder: [{ sep: true }, { label: '上传到百度网盘' }, { label: '同步至其它设备' }] } });
    const encrypt = item('shellex:encrypt', { scenes: ['folder'], source: win, hiddenIn: ['folder'] });
    const chatgpt = item('pkg:chatgpt', { kind: 'packaged', layer: 'modern', scenes: ['folder'], name: 'Open project in ChatGPT' });
    const bandizip = item('pkg:bandizip', { kind: 'packaged', layer: 'modern', scenes: ['folder'], name: 'Bandizip', stateFailed: true });
    const rows: ClassicRow[] = [
      { label: '打开(O)', verb: 'open' },
      { label: '搜索 Everything...', verb: 'everything', item: everything.id },
      { label: 'Open Git GUI here', verb: 'git_gui', item: gui.id },
      { label: '在新进程中打开(P)', verb: 'opennewprocess', extended: true },
      { label: '压缩为“项目.zip”', item: bdz.id },
      { sep: true },
      { label: '属性(R)', verb: 'properties' },
    ];
    const all = [gui, everything, bdz, defender, baidu, encrypt, chatgpt, bandizip];
    const draw = (pending: Record<string, boolean> = {}, shift = false) =>
      labels(buildPreview('folder', 'classic', all, pending, { ...win11, shift, classic: { folder: rows }, guess: () => 'window', icon: () => null }));
    // 打包扩展在同类型（Directory）的静态命令前面；Defender 不在资源管理器里不干活，按名字补在第三方扩展后面；
    // 加密是 Windows 说这里不出现的；问 Bandizip 显不显示时出错了，经典菜单里不放
    expect(draw()).toEqual(['打开(O)', '搜索 Everything...', 'Open project in ChatGPT', 'Open Git GUI here', '压缩为“项目.zip”', '使用 Microsoft Defender 扫描', '—', '属性(R)']);
    // 刚关掉的不画；刚打开的扩展用它自己加的那几行
    expect(draw({ [gui.id]: false, [baidu.id]: true })).toEqual(['打开(O)', '搜索 Everything...', 'Open project in ChatGPT', '压缩为“项目.zip”', '使用 Microsoft Defender 扫描', '上传到百度网盘', '同步至其它设备', '—', '属性(R)']);
    // 按住 Shift 才有的行
    expect(draw({}, true)).toContain('在新进程中打开(P)');
  });

  it('shows the pictures of the real menu, and guesses only where Windows gave none', () => {
    const git = item('verb:git:x', { scenes: ['folder'] });
    const plain = item('verb:plain:x', { scenes: ['folder'] });
    const drawn = item('shellex:drawn', { scenes: ['folder'] });
    const all = [git, plain, drawn];
    const pictures = (rows: ClassicRow[]) =>
      buildPreview('folder', 'classic', all, {}, { ...win11, classic: { folder: rows }, guess: () => 'window', icon: () => 'app.png' }).map((r) => (r.type === 'item' ? (r.img ?? r.icon ?? null) : '-'));
    const rows: ClassicRow[] = [
      { label: '打开', icon: 'open.png' },
      { label: 'Git', item: git.id, icon: 'git.png' },
      { label: '没有图标', item: plain.id },
      { label: '自己画的', item: drawn.id, drawn: true },
    ];
    expect(pictures(rows)).toEqual(['open.png', 'git.png', null, 'app.png']);
    // 以前的扫描结果里没有图标：照旧用软件的
    expect(pictures(rows.map(({ icon: _, ...r }) => r))).toEqual([null, 'app.png', 'app.png', 'app.png']);
  });

  it('starts with Open only when an app opens the file, and with its icon', () => {
    const first = (open?: Partial<Record<Scene, string | null>>) => {
      const r = buildPreview('file', 'modern', [], {}, { ...win11, open, guess: () => 'window', icon: () => null })[0];
      return r.type === 'item' ? [r.key, r.img ?? null] : null;
    };
    expect(first({ file: 'word.png' })).toEqual(['sys:open', 'word.png']);
    expect(first({ file: null })).toEqual(['sys:open', null]);
    expect(first({ folder: 'explorer.png' })).toEqual(['sys:openwith', null]);
    // 还没问过（旧的扫描结果）：照常显示
    expect(first(undefined)).toEqual(['sys:open', null]);
  });

  it('shows the BitLocker entry that fits the drive right now, and no other', () => {
    const lock = item('verb:encrypt-bde-elev:x', { kind: 'staticVerb', name: 'Turn on BitLocker', scenes: ['drive'] });
    const manage = item('verb:manage-bde:x', { kind: 'staticVerb', name: 'Manage BitLocker', scenes: ['drive'] });
    const names = (pending: Record<string, boolean>) =>
      buildPreview('drive', 'modern', [lock, manage], pending, { ...win11, classic: { drive: [{ label: 'Turn on BitLocker', item: lock.id }] }, guess: () => 'window', icon: () => null }).flatMap((r) => (r.type === 'item' && r.item ? [r.label] : []));
    expect(names({})).toEqual(['Turn on BitLocker']);
    expect(names({ [lock.id]: false })).toEqual([]);
  });

  it('names every built-in icon the way the scan does', () => {
    // 扫描时按 menuicons.rs 里的表读图标，预览按 native 取：名字对不上就悄悄退回自己画的，所以在这里核对
    const table = readFileSync('crates/tidyclick-core/src/win/menuicons.rs', 'utf8').split('const FILES')[1].split('];')[0];
    const read = [...table.matchAll(/\("(\w+)", "/g)].map((m) => m[1]);
    const share = item(SHARE_WITH, { scenes: ['file', 'image'], source: { ...src, system: true } });
    const star = item('verb:pintohomefile:x', { kind: 'staticVerb', scenes: ['file', 'image'], source: { ...src, system: true } });
    const app = item('pkg:a', { kind: 'packaged', layer: 'modern', scenes: ['file'] });
    const lock = item('verb:encrypt-bde-elev:x', { kind: 'staticVerb', scenes: ['drive'], source: { ...src, system: true } });
    const opts = { ...win11, build: 26100, ai: true, phone: ['file', 'image'] as Scene[], ext: '.png', classic: { drive: [{ label: 'BitLocker', item: lock.id }] }, guess: () => 'window' as const, icon: () => null, folder: 'folder.png' };
    const used = new Set<string>();
    const bare: string[] = [];
    const visit = (rows: PreviewRow[]) => {
      for (const r of rows) {
        if (r.type === 'sep' || r.item?.kind === 'packaged') continue;
        if (r.native) used.add(r.native);
        // “打开”用的是软件的图标，“新建”里的文件夹用系统的文件夹图标
        else if (r.icon && !r.img && r.key !== 'sys:open') bare.push(r.key);
        visit(childRows(r, 'modern', [], {}, opts) ?? []);
      }
    };
    for (const newMenu of [false, true]) for (const scene of ['file', 'folder', 'image', 'drive', 'background'] as const) visit(buildPreview(scene, 'modern', [share, star, app, lock], {}, { ...opts, newMenu }));
    for (const scene of ['file', 'folder', 'drive'] as const) for (const q of quickBar(scene)) used.add(q.native);
    expect(bare).toEqual([]);
    expect([...used].sort()).toEqual([...new Set(read)].sort());
  });

  it('draws entries that were just turned on with their own pictures too', () => {
    const power = item('shellex:power', { scenes: ['folder'], enabled: false, menuRows: { folder: [{ label: '重命名(E)', icon: 'rename.png' }, { label: '没有图标' }] } });
    const verb = item('verb:quiet:x', { kind: 'staticVerb', scenes: ['folder'], enabled: false });
    const rows = buildPreview('folder', 'classic', [power, verb], { [power.id]: true, [verb.id]: true }, {
      ...win11,
      classic: { folder: [{ label: '打开', icon: 'open.png' }] },
      guess: () => 'window',
      icon: (i) => itemIcon(i, true),
    });
    expect(rows.map((r) => (r.type === 'item' ? (r.img ?? r.icon ?? null) : '-'))).toEqual(['open.png', null, 'rename.png', null]);
  });

  it('lets the other entry step in when an app registers one line twice', () => {
    const name = 'Edit with App';
    const fresh = item('pkg:npp', { kind: 'packaged', layer: 'modern', name });
    const old = item('verb:npp:x', { kind: 'staticVerb', name });
    const all = [fresh, old, item('verb:other:x', { kind: 'staticVerb', name: 'Something else' })];
    const draw = (pending: Record<string, boolean>, classicOff: string[] = []) =>
      buildPreview('file', 'classic', all, pending, { ...win11, classicOff, classic: { file: [{ label: '打开' }, { label: `${name}(E)`, item: fresh.id }] }, guess: () => 'window', icon: () => null });
    const line = (rows: ReturnType<typeof draw>) => rows.flatMap((r) => (r.type === 'item' && r.item ? [[r.item.id, r.label, r.twins?.map((x) => x.id)]] : []));
    // 只显示一行，关掉这一行要两项一起关
    expect(line(draw({}))).toEqual([[fresh.id, `${name}(E)`, [old.id]]]);
    expect(line(draw({ [fresh.id]: false }))).toEqual([[old.id, `${name}(E)`, []]]);
    expect(line(draw({ [fresh.id]: false, [old.id]: false }))).toEqual([]);
    // 生成菜单时另一项是关着的：不知道会不会只显示一个，不算
    expect(line(draw({ [fresh.id]: false }, [old.id]))).toEqual([[old.id, name, undefined]]);
  });

  it('adds packaged entries that Windows had not loaded yet when it made the menu', () => {
    const at = ['HKEY_CLASSES_ROOT\\*\\shell\\fav'];
    const fav = item('verb:fav:x', { kind: 'staticVerb', name: 'Favorites', locations: at });
    const merge = item('pkg:merge', { kind: 'packaged', layer: 'modern', name: 'Merge', source: { ...src, id: 'merge' } });
    const term = item('pkg:term', { kind: 'packaged', layer: 'modern', name: 'Terminal', source: { ...src, id: 'term' } });
    const failed = item('pkg:failed', { kind: 'packaged', layer: 'modern', name: 'Failed', stateFailed: true });
    const hidden = item('pkg:hidden', { kind: 'packaged', layer: 'modern', name: 'Hidden', hiddenIn: ['file'] });
    // Notepad++：旧的先占着这一行，新的来了也是替掉它
    const oldNpp = item('verb:npp:x', { kind: 'staticVerb', name: 'Edit with App', locations: at });
    const newNpp = item('pkg:npp', { kind: 'packaged', layer: 'modern', name: 'Edit with App' });
    const all = [fav, merge, term, failed, hidden, oldNpp, newNpp];
    const draw = (rows: ClassicRow[]) => labels(buildPreview('file', 'classic', all, {}, { ...win11, classic: { file: rows }, guess: () => 'window', icon: () => null }));
    const tail: ClassicRow[] = [{ label: 'Edit with App', item: oldNpp.id }, { label: 'Favorites', item: fav.id }];
    expect(draw([{ label: 'Open with' }, ...tail])).toEqual(['Open with', 'Merge', 'Terminal', 'Edit with App', 'Favorites']);
    expect(draw([{ label: 'Open with' }, { label: 'Terminal', item: term.id }, ...tail])).toEqual(['Open with', 'Terminal', 'Merge', 'Edit with App', 'Favorites']);
  });

  it('uses the icon seen in the real menu for an extension, not the one of its software', () => {
    const source = { ...src, icon: 'software.png' };
    expect(itemIcon(item('shellex:a', { source, menuIcon: 'menu.png' }), true)).toBe('menu.png');
    expect(itemIcon(item('shellex:a', { source }), true)).toBe('software.png');
    expect(itemIcon(item('shellex:a', { source, menuIcon: 'menu.png' }))).toBe('software.png');
    expect(itemIcon(item('verb:a', { kind: 'staticVerb', source }), true)).toBeNull();
  });

  it('never writes "X context menu" in the menu when the real text is unknown', () => {
    const quark = item('shellex:quark', { name: 'App 右键扩展' });
    const other = item('shellex:other', { name: 'App context menu' });
    const named = item('shellex:named', { name: 'Better context menu' });
    const rows = buildPreview('file', 'classic', [quark, other, named], {}, { ...win11, classic: { file: [{ label: '打开' }] }, guess: () => 'window', icon: () => null });
    expect(labels(rows)).toEqual(['打开', 'App', 'App', 'Better context menu']);
  });
});

describe('submenus in the preview', () => {
  const icons = { guess: () => 'window' as const, icon: () => null };
  const word = item('new:.docx', { kind: 'shellNew', scenes: ['new'], name: 'Word' });
  const usb = item('sendto:usb', { kind: 'sendTo', scenes: ['sendTo'], name: 'USB' });
  const labels = (rows: ReturnType<typeof childRows>) => rows?.map((r) => (r.type === 'sep' ? '-' : r.label));
  const row = (over: object) => ({ type: 'item' as const, key: 'k', label: '', hint: '›', ...over });

  it('ticks what the desktop uses now, with icons and shortcuts in the Win11 menu only', () => {
    const view = (mode: 'modern' | 'classic', desktop?: DesktopView) =>
      childRows(row({ key: 'sys:view' }), mode, [], {}, { ...icons, desktop })!.map((r) => (r.type === 'sep' ? '-' : [r.label, r.mark, r.icon, r.hint].filter(Boolean).join(' ')));
    const now = { iconSize: 32, autoArrange: true, snapToGrid: false, showIcons: true };
    expect(view('modern', now)).toEqual([
      '大图标 off iconsLarge Ctrl+Shift+2',
      '中等图标 off iconsMedium Ctrl+Shift+3',
      '小图标 dot grid Ctrl+Shift+4',
      '-',
      '自动排列图标 check autoArrange',
      '将图标与网格对齐 off snapGrid',
      '-',
      '显示桌面图标 check desktopIcons',
    ]);
    expect(view('classic', now)).toEqual(['大图标 off', '中等图标 off', '小图标 dot', '-', '自动排列图标 check', '将图标与网格对齐 off', '-', '显示桌面图标 check']);
    // Unknown: the way Windows starts out
    expect(view('classic')).toEqual(['大图标 off', '中等图标 dot', '小图标 off', '-', '自动排列图标 off', '将图标与网格对齐 check', '-', '显示桌面图标 check']);
  });

  it('lists the real New and Send to entries, so they can be switched off there', () => {
    const all = [word, usb];
    const fresh = childRows(row({ key: 'sys:new', label: '新建' }), 'modern', all, {}, icons);
    expect(fresh?.flatMap((r) => (r.type === 'item' && r.item ? [r.item.id] : []))).toEqual(['new:.docx']);
    // rows Windows generated only carry a label, with the access key in brackets
    expect(labels(childRows(row({ key: 'win:9', label: '发送到(N)' }), 'classic', all, {}, icons))).toEqual(['USB']);
    expect(childRows(row({ key: 'win:9', label: 'Send to' }), 'classic', all, { 'sendto:usb': false }, icons)).toBeNull();
  });

  it('shows what Windows reported for an app submenu, and nothing when it is unknown', () => {
    const children: ClassicRow[] = [{ label: 'Add' }, { sep: true }, { label: 'CRC', submenu: true }];
    expect(labels(childRows(row({ item: classic, children }), 'classic', [], {}, icons))).toEqual(['Add', '-', 'CRC']);
    expect(childRows(row({ item: classic }), 'classic', [], {}, icons)).toBeNull();
    expect(childRows(row({ item: classic, hint: undefined, children }), 'classic', [], {}, icons)).toBeNull();
  });

  it('opens beside the menu when there is room, otherwise under or over the row', () => {
    const sub = { w: 200, h: 120 };
    const at = { y: 100, height: 30 };
    expect(placeFlyout({ left: -80, right: 600, top: 0, bottom: 700 }, at, 268, sub)).toMatchObject({ x: 263, y: 94 });
    expect(placeFlyout({ left: -80, right: 300, top: 0, bottom: 700 }, at, 268, sub)).toMatchObject({ x: 92, y: 133 });
    expect(placeFlyout({ left: -80, right: 300, top: 0, bottom: 420 }, { y: 300, height: 30 }, 268, sub)).toMatchObject({ y: 177, origin: 'left bottom' });
  });
});
