import type { CSSProperties } from 'react';
import type { IconName } from '../lib/icons';
import { markColor, markText } from '../lib/format';
import type { MenuItem, Source } from '../lib/types';
import { useIconTone } from '../lib/iconTone';
import { Icon } from './Icon';

/** 软件的真实图标。全白、全黑的图标在同色的界面上看不见，垫一块反色的底（颜色见 styles.css 的 .app-img） */
export function AppImg({ src, size }: { src: string; size: number }) {
  const tone = useIconTone(src);
  return <img src={src} alt="" width={size} height={size} className="app-img flex-none" data-tone={tone} style={{ '--pad': `${Math.max(1, Math.round(size * 0.13))}px`, borderRadius: Math.round(size * 0.27) } as CSSProperties} draggable={false} />;
}

/** 来源软件的图标：认得准就用真实的，拿不准就用字母标记，不借别的程序的 */
export function SourceTile({ source, size = 22 }: { source: Source; size?: number }) {
  if (source.icon) return <AppImg src={source.icon} size={size} />;
  if (source.system) {
    return (
      <span
        aria-hidden="true"
        className="flex flex-none items-center justify-center"
        style={{ width: size, height: size, borderRadius: Math.round(size * 0.27), background: 'var(--neutral-soft)', color: 'var(--text-2)' }}
      >
        <Icon name="panes" size={Math.round(size * 0.64)} strokeWidth={1.9} />
      </span>
    );
  }
  return (
    <span
      aria-hidden="true"
      className="flex flex-none items-center justify-center font-semibold text-white"
      style={{
        width: size,
        height: size,
        borderRadius: Math.round(size * 0.27),
        background: markColor(source.name),
        fontSize: Math.round(size * 0.45),
        letterSpacing: '-0.02em',
      }}
    >
      {markText(source.name)}
    </span>
  );
}

/** 按名字和来源猜一个线性图标 */
export function guessIcon(item: Pick<MenuItem, 'name' | 'kind' | 'source'>): IconName {
  const s = `${item.name} ${item.source.name}`.toLowerCase();
  const rules: [RegExp, IconName][] = [
    [/terminal|终端|bash|powershell|cmd|命令/, 'terminal'],
    [/code|编辑器|notepad|sublime|vim|jetbrains|idea/, 'code'],
    [/zip|rar|压缩|解压|archive|7-zip|bandizip/, 'archive'],
    [/defender|扫描|scan|virus|病毒|security|安全/, 'shield'],
    [/git/, 'branch'],
    [/rename|重命名/, 'pen'],
    [/resize|大小|尺寸/, 'resize'],
    [/lock|占用|using this file|使用此文件/, 'lock'],
    [/nvidia|amd|intel|显卡|graphics/, 'chip'],
    [/format|格式化/, 'eraser'],
    [/收藏|favorite/, 'star'],
    [/固定|pin/, 'pin'],
    [/脱机|offline|onedrive|同步|sync|云|cloud|网盘/, 'cloud'],
    [/以前的版本|还原|previous version|restore/, 'history'],
    [/加密|encrypt|bitlocker|所有权|权限|access/, 'lock'],
    [/兼容|疑难|compatib|troubleshoot/, 'settings'],
    [/旋转|rotate/, 'refresh'],
    [/壁纸|背景|wallpaper|background/, 'desktop'],
    [/图片|照片|画图|photo|image|paint/, 'image'],
    [/工作文件夹|work folders/, 'folder'],
    [/share|共享|send|发送|投射|cast/, 'share'],
    [/copy|复制|path|地址|路径/, 'path'],
    [/open|打开/, 'open'],
  ];
  for (const [re, ic] of rules) if (re.test(s)) return ic;
  if (item.kind === 'shellNew') return /文件夹|folder/.test(s) ? 'folder' : 'newFile';
  if (item.kind === 'sendTo') return 'send';
  return 'window';
}

/**
 * 菜单项的图标。自己没带图标时，第三方扩展借用所属软件的图标；
 * forMenu（画预览时）：扩展用它在菜单里真正显示的那个，静态命令没写 Icon 时资源管理器不显示图标，所以不借。
 */
export function itemIcon(item: Pick<MenuItem, 'icon' | 'kind' | 'source' | 'menuIcon'>, forMenu = false): string | null {
  if (forMenu && item.kind === 'shellEx' && item.menuIcon) return item.menuIcon;
  if (item.icon) return item.icon;
  if (forMenu && item.menuIcon) return item.menuIcon;
  if (forMenu && item.kind === 'staticVerb') return null;
  return item.source.icon ?? null;
}

export function MenuIconTile({ src, size }: { src: string; size: number }) {
  const inner = Math.min(16, size);
  return (
    <span className="flex flex-none items-center justify-center" style={{ width: size, height: size, borderRadius: Math.round(size * 0.27), background: size > 18 ? 'var(--neutral-soft)' : undefined }}>
      <AppImg src={src} size={inner} />
    </span>
  );
}

/** 列表、详情里代表一项的图标：自己带的图标优先，其次是所属软件的，再次是菜单里显示的；都没有时系统项用线条图标，软件用字母标记 */
export function ItemGlyph({ item, size = 22, on = true }: { item: MenuItem; size?: number; on?: boolean }) {
  const img = itemIcon(item);
  // 软件的图标认不准时，用右键菜单里真正显示的那个小图标。它只有 16px 左右，不放大，放在一块底上
  const small = !img && !item.source.system ? item.menuIcon : null;
  return (
    <span className="flex flex-none items-center justify-center" style={{ width: size, height: size, filter: on ? 'none' : 'grayscale(1)', opacity: on ? 1 : 0.5, transition: 'filter .24s var(--ease-out), opacity .24s var(--ease-out)' }}>
      {img ? <AppImg src={img} size={size} /> : small ? <MenuIconTile src={small} size={size} /> : item.source.system ? <Icon name={guessIcon(item)} size={Math.round(size * 0.74)} /> : <SourceTile source={item.source} size={size} />}
    </span>
  );
}
