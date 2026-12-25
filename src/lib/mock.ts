// 浏览器里开发界面用的模拟后端（不在 Tauri 里运行时自动启用）。
// 数据取自设计稿，行为尽量和 Rust 端一致：快照、单条撤销、整体还原、撤销还原。

import type {
  ApplyRequest,
  ApplyResult,
  ChangeRecord,
  ClassicUpdate,
  CustomSpec,
  ExplorerStatus,
  MenuItem,
  ProgramInfo,
  RestoreResult,
  ScanResult,
  Snapshot,
  Source,
  State,
} from './types';

const SRC: Record<string, Source> = {
  sys: { id: 'windows', name: 'Windows', publisher: 'Microsoft 系统自带', system: true },
  code: { id: 'vscode', name: 'Visual Studio Code', publisher: 'Microsoft Corporation', system: false },
  pt: { id: 'powertoys', name: 'PowerToys', publisher: 'Microsoft Corporation', system: false },
  zip: { id: '7zip', name: '7-Zip', publisher: 'Igor Pavlov', system: false },
  def: { id: 'defender', name: 'Microsoft Defender', publisher: 'Microsoft Corporation', system: false },
  git: { id: 'git', name: 'Git for Windows', publisher: 'The Git Development Community', system: false },
  nv: { id: 'nvidia', name: 'NVIDIA 显卡驱动', publisher: 'NVIDIA Corporation', system: false },
  term: { id: 'terminal', name: 'Windows Terminal', publisher: 'Microsoft Corporation', system: false },
  clip: { id: 'clipchamp', name: 'Clipchamp', publisher: 'Microsoft Corporation', system: false },
  note: { id: 'notepad', name: '记事本', publisher: 'Microsoft Corporation', system: false },
  paint: { id: 'paint', name: '画图', publisher: 'Microsoft Corporation', system: false },
  yun: { id: 'netdisk', name: '某网盘', publisher: 'Example Netdisk Co., Ltd.', system: false },
  word: { id: 'word', name: 'Microsoft Word', publisher: 'Microsoft Corporation', system: false },
  play: { id: 'player', name: '某播放器', publisher: 'Example Media Co., Ltd.', system: false },
  rar: { id: 'winrar', name: 'WinRAR', publisher: 'win.rar GmbH', system: false },
};

const IMAGE_TYPES = ['.png', '.jpg', '.jpeg', '.gif', '.bmp', '.webp', '.heic'];

type Seed = Omit<MenuItem, 'needsRestart' | 'needsAdmin' | 'detail' | 'locations' | 'icon' | 'extended' | 'submenu' | 'fileTypes' | 'rawName' | 'foreign'> &
  Partial<Pick<MenuItem, 'submenu' | 'extended' | 'detail' | 'fileTypes' | 'rawName' | 'foreign'>>;

const SEED: Seed[] = [
  { id: 'term', name: '在终端中打开', kind: 'packaged', layer: 'modern', scenes: ['folder', 'background'], enabled: true, source: SRC.term },
  { id: 'code', name: '通过 Code 打开', kind: 'packaged', layer: 'modern', scenes: ['file', 'folder', 'background'], enabled: true, source: SRC.code },
  { id: 'rename', name: '使用 PowerRename 重命名', kind: 'packaged', layer: 'modern', scenes: ['file', 'folder', 'image'], enabled: true, source: SRC.pt },
  { id: 'lock', name: '什么正在使用此文件？', kind: 'packaged', layer: 'modern', scenes: ['file', 'folder', 'image'], enabled: false, source: SRC.pt },
  { id: 'resize', name: '调整图片大小', kind: 'packaged', layer: 'modern', scenes: ['image'], enabled: true, source: SRC.pt, fileTypes: IMAGE_TYPES, hiddenIn: ['image'] },
  { id: 'clip', name: '使用 Clipchamp 编辑', kind: 'packaged', layer: 'modern', scenes: ['image'], enabled: true, source: SRC.clip, fileTypes: ['.jpg', '.jpeg', '.mp4'] },
  { id: 'notepad', name: '在记事本中编辑', kind: 'packaged', layer: 'modern', scenes: ['file'], enabled: true, source: SRC.note, fileTypes: ['.txt', '.log', '.ini', '.md'] },
  { id: 'yun', name: '某网盘 右键扩展', rawName: 'YunShellExt', kind: 'shellEx', layer: 'classic', scenes: ['file', 'folder'], enabled: true, source: SRC.yun, costMs: 320 },
  { id: 'zip', name: '7-Zip', kind: 'shellEx', layer: 'classic', scenes: ['file', 'folder', 'drive'], enabled: true, source: SRC.zip, submenu: true, menuRows: { file: [{ label: '7-Zip', submenu: true, children: ['添加到压缩包…', '添加到“报告.7z”', '添加到“报告.zip”', '', 'CRC SHA'].map((label) => (label ? { label, submenu: label === 'CRC SHA' } : { sep: true })) }] } },
  { id: 'scan', name: '使用 Microsoft Defender 扫描', kind: 'shellEx', layer: 'classic', scenes: ['file', 'folder', 'drive'], enabled: true, source: SRC.def, costMs: 14 },
  { id: 'gitbash', name: 'Open Git Bash here', kind: 'staticVerb', layer: 'classic', scenes: ['folder', 'background'], enabled: false, source: SRC.git },
  { id: 'gitgui', name: 'Open Git GUI here', kind: 'staticVerb', layer: 'classic', scenes: ['folder', 'background'], enabled: false, source: SRC.git },
  { id: 'nv', name: 'NVIDIA 控制面板', kind: 'shellEx', layer: 'classic', scenes: ['background'], enabled: true, source: SRC.nv, costMs: 22 },
  { id: 'ps', name: '在此处打开 PowerShell 窗口', kind: 'staticVerb', layer: 'classic', scenes: ['folder', 'background'], enabled: true, source: SRC.sys, extended: true },
  { id: 'pinstart', name: '固定到“开始”屏幕', kind: 'shellEx', layer: 'classic', scenes: ['folder', 'drive'], enabled: true, source: SRC.sys },
  { id: 'cast', name: '投射到设备', kind: 'shellEx', layer: 'classic', scenes: ['file', 'image'], enabled: true, source: SRC.sys, submenu: true },
  { id: 'bitlocker', name: '启用 BitLocker', kind: 'staticVerb', layer: 'classic', scenes: ['drive'], enabled: true, source: SRC.sys },
  // 被别的工具（比如 ContextMenuManager）停用的
  { id: 'rar', name: 'WinRAR', kind: 'shellEx', layer: 'classic', scenes: ['file', 'folder'], enabled: false, source: SRC.rar, foreign: true, submenu: true },
  { id: 'verb:pintohomefile:c:\\windows\\system32\\windows.storage.dll', name: '添加到收藏夹', kind: 'staticVerb', layer: 'classic', scenes: ['file'], enabled: true, source: SRC.sys },
  { id: 'burn', name: '刻录光盘映像', kind: 'staticVerb', layer: 'classic', scenes: ['file'], enabled: true, source: SRC.sys, fileTypes: ['.iso', '.img'] },
  // 软件已经卸载，菜单项还留着
  { id: 'play', name: '添加到播放列表', kind: 'staticVerb', layer: 'classic', scenes: ['file', 'folder'], enabled: true, source: SRC.play, missing: true, file: 'C:\\Program Files\\某播放器\\player.exe' },
  // PowerToys 同时注册了新旧两种扩展，经典菜单里会出现两行一样的
  { id: 'rename-old', name: '使用 PowerRename 重命名', kind: 'shellEx', layer: 'classic', scenes: ['file', 'folder'], enabled: true, source: SRC.pt },
  // “新建”
  { id: 'new:.lnk', name: '快捷方式', kind: 'shellNew', layer: 'classic', scenes: ['new'], enabled: true, source: SRC.sys },
  { id: 'new:.library-ms', name: '库', kind: 'shellNew', layer: 'classic', scenes: ['new'], enabled: true, source: SRC.sys },
  // 新版记事本、画图在应用包里自带的“新建”项，Windows 没有提供关闭方法
  { id: 'new:.txt', name: '文本文档', kind: 'shellNew', layer: 'classic', scenes: ['new'], enabled: true, source: SRC.note, locked: true },
  { id: 'new:.zip', name: '压缩(zipped)文件夹', kind: 'shellNew', layer: 'classic', scenes: ['new'], enabled: true, source: SRC.sys },
  { id: 'new:.bmp', name: 'BMP 图像', kind: 'shellNew', layer: 'classic', scenes: ['new'], enabled: true, source: SRC.paint, locked: true },
  { id: 'new:.rtf', name: 'RTF 文档', kind: 'shellNew', layer: 'classic', scenes: ['new'], enabled: true, source: SRC.sys },
  { id: 'new:.docx', name: 'Microsoft Word 文档', kind: 'shellNew', layer: 'classic', scenes: ['new'], enabled: true, source: SRC.word },
  // “发送到”
  { id: 'sendto:zip', name: '压缩(zipped)文件夹', kind: 'sendTo', layer: 'classic', scenes: ['sendTo'], enabled: true, source: SRC.sys },
  { id: 'sendto:desk', name: '桌面快捷方式', kind: 'sendTo', layer: 'classic', scenes: ['sendTo'], enabled: true, source: SRC.sys },
  { id: 'sendto:docs', name: '文档', kind: 'sendTo', layer: 'classic', scenes: ['sendTo'], enabled: true, source: SRC.sys },
  { id: 'sendto:mail', name: '邮件收件人', kind: 'sendTo', layer: 'classic', scenes: ['sendTo'], enabled: false, source: SRC.sys },
  { id: 'sendto:bt', name: '蓝牙设备', kind: 'sendTo', layer: 'classic', scenes: ['sendTo'], enabled: true, source: SRC.sys },
  { id: 'sendto:yun', name: '某网盘', kind: 'sendTo', layer: 'classic', scenes: ['sendTo'], enabled: true, source: SRC.yun },
];

function makeItems(): MenuItem[] {
  return SEED.map((s) => ({
    submenu: false,
    extended: false,
    icon: null,
    ...s,
    needsRestart: s.kind !== 'staticVerb' && s.kind !== 'sendTo',
    needsAdmin: s.kind === 'sendTo' ? false : s.kind !== 'staticVerb' || s.source.system,
    foreign: s.foreign ?? false,
    detail: s.detail ?? (s.kind === 'staticVerb' ? `"C:\\Program Files\\${s.source.name}\\${s.id}.exe" "%V"` : `C:\\Program Files\\${s.source.name}\\${s.id}.dll`),
    locations: [`HKEY_CLASSES_ROOT\\Directory\\shell\\${s.id}`],
    fileTypes: s.fileTypes ?? [],
    rawName: s.rawName ?? null,
  }));
}

const HOUR = 3_600_000;
const now = Date.now();
let seq = 0;
const nid = (p: string) => `${p}-${Date.now().toString(36)}-${(seq++).toString(36)}`;

interface MockChange extends ChangeRecord {
  /** 添加 / 删除的那一项，撤销时放回去或拿掉 */
  item?: MenuItem;
  /** 恢复时要设回的开关状态 */
  before?: boolean;
  after?: boolean;
  reverts?: [string, string];
  /** 模拟“在 Tidyclick 之外又被改过”：撤销时要用户确认 */
  drifted?: boolean;
}
interface MockSnapshot extends Snapshot {
  changes: MockChange[];
}

const db = {
  items: makeItems(),
  classicMenu: false,
  history: [] as MockSnapshot[],
  restartPending: false,
};

/** 改动涉及要重启资源管理器才生效的项 */
function touchRestart(itemId: string | null | undefined) {
  const it = itemId ? db.items.find((i) => i.id === itemId) : undefined;
  if (!itemId || it?.needsRestart) db.restartPending = true;
}

function conflictError(names: string[]) {
  const who = names.slice(0, 3).map((n) => `「${n}」`).join('') + (names.length > 3 ? `等 ${names.length} 项` : '');
  return { code: 'conflict', message: `${who}在 Tidyclick 之外又被改过，可能是别的软件或手动改的。继续撤销会覆盖那次修改。` };
}

function detail(it: MenuItem, verb = '') {
  const layer = it.layer === 'modern' ? 'Win11 一级菜单' : '经典菜单';
  const scenes = it.scenes.map((s) => ({ file: '文件', folder: '文件夹', background: '空白处', image: '图片', drive: '驱动器', new: '新建', sendTo: '发送到' })[s]).join('、');
  return `${it.source.name}${verb} · ${scenes} · ${layer}`;
}

function seedHistory() {
  const byId = (id: string) => db.items.find((i) => i.id === id)!;
  db.history = [
    {
      id: 's4',
      time: now - 0.3 * HOUR,
      title: '检测到新菜单项',
      kind: 'detected',
      changes: [{ id: 'a1', action: 'added', itemId: 'clip', name: '使用 Clipchamp 编辑', detail: detail(byId('clip'), ' 更新时添加'), undone: false }],
    },
    {
      id: 's3',
      time: now - 0.7 * HOUR,
      title: '整理文件夹菜单',
      kind: 'manual',
      changes: [
        { id: 'b1', action: 'disable', itemId: 'gitbash', name: 'Open Git Bash here', detail: detail(byId('gitbash')), undone: false, before: true, after: false },
        { id: 'b2', action: 'disable', itemId: 'gitgui', name: 'Open Git GUI here', detail: detail(byId('gitgui')), undone: false, before: true, after: false },
        { id: 'b3', action: 'disable', itemId: 'lock', name: '什么正在使用此文件？', detail: detail(byId('lock')), undone: false, before: true, after: false, drifted: true },
      ],
    },
    {
      id: 's2',
      time: now - 22 * HOUR,
      title: 'Win11 默认显示经典菜单',
      kind: 'manual',
      changes: [{ id: 'c1', action: 'classicOn', itemId: null, name: '默认右键菜单样式', detail: 'Win11 新菜单 → 经典菜单 · 已重启资源管理器', undone: true, before: false, after: true }],
    },
    {
      // 关掉以后，显卡驱动更新时又把它打开了
      id: 's1b',
      time: now - 49 * HOUR,
      title: '关闭「NVIDIA 控制面板」',
      kind: 'manual',
      changes: [{ id: 'e1', action: 'disable', itemId: 'nv', name: 'NVIDIA 控制面板', detail: detail(byId('nv')), undone: false, before: true, after: false }],
    },
    {
      id: 's1',
      time: now - 50 * HOUR,
      title: '首次扫描',
      kind: 'baseline',
      changes: [{ id: 'd1', action: 'baseline', itemId: null, name: `记录了 ${db.items.length} 个菜单项`, detail: '作为最初状态保存，可随时回到这里', undone: false }],
    },
  ];
}
seedHistory();
// 地址后面加 ?fresh：像第一次打开那样，只有首次扫描的快照；加 ?lapsed：经典菜单被 Windows 更新改回去了；加 ?newmenu：换上了 2026 年 11 月的新版菜单
const flags = globalThis.location?.search ?? '';
if (flags.includes('fresh')) db.history = db.history.filter((s) => s.kind === 'baseline');
const lapsed = flags.includes('lapsed');
const newMenu = lapsed || flags.includes('newmenu');

const clone = <T,>(v: T): T => structuredClone(v);
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

function scanResult(): ScanResult {
  return { items: clone(db.items), classicMenu: db.classicMenu, classicLapsed: lapsed && !db.classicMenu, newMenu, elevated: true, os: { build: 26100, win11: true }, scannedAt: Date.now(), phoneScenes: ['file', 'image'], aiActions: true, desktop: { iconSize: 48, autoArrange: true, snapToGrid: true, showIcons: true } };
}
const publicHistory = (): Snapshot[] =>
  db.history.map((s) => ({ ...s, changes: s.changes.map(({ before: _b, after: _a, reverts: _r, drifted: _d, ...c }) => c) }));
const state = (): State => ({ scan: scanResult(), history: publicHistory(), restartPending: db.restartPending });

function setEnabled(itemId: string | null | undefined, v: boolean | undefined) {
  if (v === undefined) return;
  if (!itemId) db.classicMenu = v;
  else {
    const it = db.items.find((i) => i.id === itemId);
    if (it) it.enabled = v;
  }
}

function findChange(snapId: string, changeId: string) {
  const s = db.history.find((x) => x.id === snapId);
  const c = s?.changes.find((x) => x.id === changeId);
  if (!s || !c) throw { code: 'notFound', message: '找不到这条改动' };
  return { s, c };
}

/** 添加的项在不在列表里 */
function placeItem(item: MenuItem | undefined, present: boolean) {
  if (!item) return;
  db.items = db.items.filter((i) => i.id !== item.id);
  if (present) db.items.push(item);
}

/** 把一条改动撤销（恢复改动前的状态） */
function revert(c: MockChange) {
  touchRestart(c.itemId);
  c.drifted = false;
  if (c.action === 'created' || c.action === 'removed') {
    placeItem(c.item, c.action === 'removed');
  } else if (c.action === 'added') {
    setEnabled(c.itemId, false);
  } else setEnabled(c.itemId, c.before);
  c.undone = true;
  if (c.reverts) {
    const o = findChange(...c.reverts).c;
    o.undone = false;
  }
}
function reapply(c: MockChange) {
  touchRestart(c.itemId);
  if (c.action === 'created' || c.action === 'removed') placeItem(c.item, c.action === 'created');
  else if (c.action === 'added') setEnabled(c.itemId, true);
  else setEnabled(c.itemId, c.after);
  c.undone = false;
  if (c.reverts) findChange(...c.reverts).c.undone = true;
}

export const mockApi = {
  async scan(): Promise<ScanResult> {
    await wait(420);
    return scanResult();
  },
  /** 模拟上次存下的扫描结果：马上就有，比真实扫描早一个小时 */
  async cachedScan(): Promise<ScanResult | null> {
    return flags.includes('fresh') ? null : { ...scanResult(), scannedAt: Date.now() - HOUR };
  },
  async history(): Promise<Snapshot[]> {
    return publicHistory();
  },
  async apply(req: ApplyRequest): Promise<ApplyResult> {
    await wait(650);
    const changes: MockChange[] = [];
    for (const p of req.changes) {
      const it = db.items.find((i) => i.id === p.itemId);
      if (!it || it.enabled === p.enabled) continue;
      changes.push({ id: nid('c'), action: p.enabled ? 'enable' : 'disable', itemId: it.id, name: it.name, detail: detail(it), undone: false, before: it.enabled, after: p.enabled });
      it.enabled = p.enabled;
      touchRestart(it.id);
    }
    if (req.classicMenu !== null && req.classicMenu !== db.classicMenu) {
      changes.push({
        id: nid('c'),
        action: req.classicMenu ? 'classicOn' : 'classicOff',
        itemId: null,
        name: '默认右键菜单样式',
        detail: req.classicMenu ? 'Win11 新菜单 → 经典菜单' : '经典菜单 → Win11 新菜单',
        undone: false,
        before: db.classicMenu,
        after: req.classicMenu,
      });
      db.classicMenu = req.classicMenu;
      db.restartPending = true;
    }
    const off = changes.filter((c) => c.action === 'disable').length;
    const title = changes.length === 1 ? `${changes[0].action === 'enable' ? '开启' : changes[0].action === 'disable' ? '关闭' : '切换'}「${changes[0].name}」` : off === changes.length ? `关闭 ${off} 个菜单项` : `调整 ${changes.length} 项`;
    const snap: MockSnapshot = { id: nid('s'), time: Date.now(), title, kind: 'manual', changes };
    if (changes.length) db.history.unshift(snap);
    return { ...state(), snapshotId: snap.id, restarted: false };
  },
  async undoChange(snapshotId: string, changeId: string, force = false): Promise<State> {
    await wait(260);
    const { c } = findChange(snapshotId, changeId);
    if (c.action === 'baseline') return state();
    if (c.drifted && !c.undone && !force) throw conflictError([c.name]);
    if (c.undone) reapply(c);
    else revert(c);
    return state();
  },
  async restoreBefore(snapshotId: string, force = false): Promise<RestoreResult> {
    await wait(700);
    const idx = db.history.findIndex((s) => s.id === snapshotId);
    if (idx < 0) throw { code: 'notFound', message: '找不到这个快照' };
    const target = db.history[idx];
    if (!force && target.kind !== 'baseline') {
      const drifted = db.history.slice(0, idx + 1).flatMap((s) => s.changes.filter((c) => c.drifted && !c.undone).map((c) => c.name));
      if (drifted.length) throw conflictError(drifted);
    }
    const changes: MockChange[] = [];
    if (target.kind === 'baseline') {
      // 回到首次扫描：mock 里简单地把所有改动都撤销
      for (const s of db.history.slice(0, idx)) for (const c of s.changes) if (!c.undone && c.action !== 'baseline') {
        changes.push(revertAsRecord(s, c));
      }
    } else {
      for (const s of db.history.slice(0, idx + 1)) for (const c of s.changes) if (!c.undone && c.action !== 'baseline') {
        changes.push(revertAsRecord(s, c));
      }
    }
    const snap: MockSnapshot = { id: nid('s'), time: Date.now(), title: target.kind === 'baseline' ? '回到首次扫描时的状态' : `还原到「${target.title}」之前`, kind: 'restore', changes };
    if (changes.length) db.history.unshift(snap);
    return { ...state(), snapshotId: snap.id, count: changes.length };
  },
  async undoRestore(snapshotId: string, _force = false): Promise<State> {
    await wait(420);
    const idx = db.history.findIndex((s) => s.id === snapshotId);
    if (idx < 0) return state();
    const snap = db.history[idx];
    for (const c of [...snap.changes].reverse()) if (!c.undone) {
      // 撤销“还原”= 重新应用原来的改动
      setEnabled(c.itemId, c.before);
      touchRestart(c.itemId);
      if (c.reverts) findChange(...c.reverts).c.undone = false;
    }
    db.history.splice(idx, 1);
    return state();
  },
  async restartExplorer(): Promise<void> {
    await wait(900);
    db.restartPending = false;
  },
  async explorerStatus(): Promise<ExplorerStatus> {
    return { windows: 2, busy: false };
  },
  async relaunchElevated(): Promise<void> {
    await wait(200);
  },
  async addCustom(spec: CustomSpec): Promise<ApplyResult> {
    await wait(320);
    const name = spec.name.trim();
    if (!name) throw { code: 'unsupported', message: '请填写菜单上显示的文字' };
    if (!spec.scenes.length) throw { code: 'unsupported', message: '请至少选择一个位置' };
    const key = `tidyclick.${Date.now().toString(36)}`;
    const item: MenuItem = {
      id: `verb:${key}:${spec.program.toLowerCase()}`,
      name,
      kind: 'staticVerb',
      layer: 'classic',
      scenes: spec.scenes,
      enabled: true,
      source: { id: 'custom', name: spec.program.split('\\').pop()!.replace(/\.exe$/i, ''), publisher: '', icon: null, system: false },
      icon: null,
      submenu: false,
      extended: false,
      needsRestart: false,
      needsAdmin: false,
      detail: `"${spec.program}" "%1"`,
      locations: spec.scenes.map((s) => `HKEY_CURRENT_USER\\Software\\Classes\\${{ file: '*', folder: 'Directory', background: 'Directory\\Background', drive: 'Drive' }[s as string] ?? s}\\shell\\${key}`),
      fileTypes: [],
      rawName: null,
      file: spec.program,
      custom: true,
    };
    placeItem(item, true);
    const snap: MockSnapshot = {
      id: nid('s'),
      time: Date.now(),
      title: `添加「${name}」`,
      kind: 'manual',
      changes: [{ id: nid('c'), action: 'created', itemId: null, name, detail: `${item.source.name} · 经典菜单`, undone: false, item }],
    };
    db.history.unshift(snap);
    return { ...state(), snapshotId: snap.id, restarted: false };
  },
  async removeCustom(itemId: string): Promise<ApplyResult> {
    await wait(260);
    const item = db.items.find((i) => i.id === itemId);
    if (!item?.custom) throw { code: 'unsupported', message: '只能删除在 Tidyclick 里添加的菜单项' };
    placeItem(item, false);
    const snap: MockSnapshot = {
      id: nid('s'),
      time: Date.now(),
      title: `删除「${item.name}」`,
      kind: 'manual',
      changes: [{ id: nid('c'), action: 'removed', itemId: item.id, name: item.name, detail: detail(item), undone: false, item }],
    };
    db.history.unshift(snap);
    return { ...state(), snapshotId: snap.id, restarted: false };
  },
  async openInRegedit(_path: string): Promise<void> {
    await wait(120);
  },
  async revealPath(_path: string): Promise<void> {
    await wait(120);
  },
  async pickProgram(): Promise<string | null> {
    await wait(200);
    return 'C:\\Program Files\\Microsoft VS Code\\Code.exe';
  },
  async programInfo(path: string): Promise<ProgramInfo> {
    return { name: /code/i.test(path) ? 'Visual Studio Code' : (path.split('\\').pop() ?? '').replace(/\.exe$/i, ''), icon: null };
  },
  async openUrl(_url: string): Promise<void> {},
  // 模拟数据里没有 Windows 生成的菜单
  onClassic(_: (u: ClassicUpdate) => void) {},
};

function revertAsRecord(s: MockSnapshot, c: MockChange): MockChange {
  const it = c.itemId ? db.items.find((i) => i.id === c.itemId) : undefined;
  const before = it ? it.enabled : db.classicMenu;
  revert(c);
  const after = it ? it.enabled : db.classicMenu;
  return {
    id: nid('r'),
    action: c.itemId ? (after ? 'enable' : 'disable') : after ? 'classicOn' : 'classicOff',
    itemId: c.itemId,
    name: c.name,
    detail: c.detail,
    undone: false,
    before,
    after,
    reverts: [s.id, c.id],
  };
}
