import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useEffect, useRef, useState, type RefObject } from 'react';
import { inTauri } from '../lib/api';
import { useStore } from '../lib/store';
import { AppIcon } from './AppIcon';
import { Icon } from './Icon';
import { SettingsIcon } from './SettingsIcon';
import { Tooltip } from './Tooltip';
import { t } from '../lib/i18n';

const isMac = typeof navigator !== 'undefined' && /Mac/.test(navigator.platform);
export const MOD = isMac ? '⌘' : 'Ctrl';

function useMaximized() {
  const [max, setMax] = useState(false);
  useEffect(() => {
    if (!inTauri) return;
    const w = getCurrentWindow();
    let un: (() => void) | undefined;
    w.isMaximized().then(setMax);
    w.onResized(() => w.isMaximized().then(setMax)).then((f) => (un = f));
    return () => un?.();
  }, []);
  return max;
}

/**
 * Win11 的贴靠布局：最大化按钮上面盖着一个透明的原生窗口（见 win/snap.rs），系统靠它弹出分屏布局。
 * 鼠标事件都到了那个窗口，这里把按钮的位置告诉它，再按它转回来的事件显示悬停、按下，并切换最大化。
 * 不是 Win11 时 Rust 那边不建这个窗口，事件不会来，按钮照常工作。
 */
function useSnapOverlay(ref: RefObject<HTMLButtonElement | null>) {
  const [state, setState] = useState({ hover: false, press: false });
  useEffect(() => {
    const el = ref.current;
    if (!inTauri || !el) return;
    const send = () => {
      const r = el.getBoundingClientRect();
      const s = window.devicePixelRatio;
      const area = { x: Math.round(r.left * s), y: Math.round(r.top * s), w: Math.round(r.width * s), h: Math.round(r.height * s) };
      void invoke('snap_area', area).catch(() => {});
    };
    send();
    // 按钮移动（窗口变宽变窄）、缩放比例变化时都会触发 resize
    const ro = new ResizeObserver(send);
    ro.observe(el);
    window.addEventListener('resize', send);
    let un: (() => void) | undefined;
    let gone = false;
    void listen<{ kind: 'hover' | 'press' | 'click'; on?: boolean }>('snap', ({ payload: p }) => {
      if (p.kind === 'click') void getCurrentWindow().toggleMaximize();
      else setState((s) => ({ ...s, [p.kind]: !!p.on }));
    }).then((f) => (gone ? f() : (un = f)));
    return () => {
      gone = true;
      ro.disconnect();
      window.removeEventListener('resize', send);
      un?.();
      void invoke('snap_area', { x: 0, y: 0, w: 0, h: 0 }).catch(() => {});
    };
  }, [ref]);
  return state;
}

/** 自绘窗口控制按钮：线宽 1，和 Windows 11 的比例一致，但用我们自己的悬停色 */
function WinButton({
  kind,
  onClick,
  label,
  buttonRef,
  hover,
  press,
}: {
  kind: 'min' | 'max' | 'restore' | 'close';
  onClick: () => void;
  label: string;
  buttonRef?: RefObject<HTMLButtonElement | null>;
  hover?: boolean;
  press?: boolean;
}) {
  const d = {
    min: 'M5 10.5h10',
    max: 'M6.5 5.5h7a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1Z',
    restore: 'M6.5 7.5h6a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-6a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1Z M8 5h6.5a1.5 1.5 0 0 1 1.5 1.5V13',
    close: 'M6 6l8 8 M14 6l-8 8',
  }[kind];
  return (
    <button
      type="button"
      ref={buttonRef}
      aria-label={label}
      onClick={onClick}
      className={`win-btn focus-inset flex h-11 w-[46px] items-center justify-center ${kind === 'close' ? 'win-close' : ''} ${hover ? 'is-hover' : ''} ${press ? 'is-press' : ''}`}
    >
      <svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <path d={d} />
      </svg>
    </button>
  );
}

export function TitleBar() {
  const setPalette = useStore((s) => s.setPalette);
  const settingsOpen = useStore((s) => s.settingsOpen);
  const setSettings = useStore((s) => s.setSettings);
  const [overSettings, setOverSettings] = useState(false);
  const max = useMaximized();
  const win = inTauri ? getCurrentWindow() : null;
  const maxRef = useRef<HTMLButtonElement>(null);
  const snap = useSnapOverlay(maxRef);

  return (
    <header
      data-tauri-drag-region
      className="relative z-20 flex h-11 flex-none items-center gap-2.5 pl-[19px]"
    >
      <AppIcon size={22} />
      <div data-tauri-drag-region className="font-semibold tracking-[-0.01em]">
        Tidyclick
      </div>

      <div data-tauri-drag-region className="flex flex-1 justify-center px-4">
        <button
          type="button"
          data-search-trigger
          onClick={() => setPalette(true)}
          className="search-trigger flex h-[30px] w-full max-w-[380px] items-center gap-2 rounded-full pr-1.5 pl-3 text-left"
        >
          <Icon name="search" size={14} strokeWidth={2} />
          <span className="flex-1 truncate">{t('搜索菜单项、软件或文件类型')}</span>
          <span className="pr-1.5 text-[11px]" style={{ color: 'var(--faint)' }}>
            {MOD} K
          </span>
        </button>
      </div>

      <Tooltip label={t('设置')}>
        <button
          type="button"
          aria-label={t('设置')}
          aria-expanded={settingsOpen}
          data-icon="settings"
          onClick={() => setSettings(!settingsOpen)}
          onPointerEnter={() => setOverSettings(true)}
          onPointerLeave={() => setOverSettings(false)}
          className="icon-btn flex h-8 w-8 items-center justify-center rounded-full"
        >
          <SettingsIcon open={settingsOpen} hover={overSettings} />
        </button>
      </Tooltip>

      {win ? (
        <div className="ml-2 flex self-stretch">
          <WinButton kind="min" label={t('最小化')} onClick={() => win.minimize()} />
          <WinButton
            kind={max ? 'restore' : 'max'}
            label={max ? t('向下还原') : t('最大化')}
            onClick={() => win.toggleMaximize()}
            buttonRef={maxRef}
            hover={snap.hover}
            press={snap.press}
          />
          <WinButton kind="close" label={t('关闭#window')} onClick={() => win.close()} />
        </div>
      ) : (
        <div className="w-2" />
      )}
    </header>
  );
}
