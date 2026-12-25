import { motion } from 'motion/react';
import { useMemo, useRef, type ReactNode } from 'react';
import { Icon } from '../../components/Icon';
import { MOD } from '../../components/TitleBar';
import { Thumb, useSlide, type Slide } from '../../components/Thumb';
import { Tooltip } from '../../components/Tooltip';
import { inPage, relTime, SCENES } from '../../lib/format';
import { useNarrow } from '../../lib/hooks';
import type { IconName } from '../../lib/icons';
import { fade, spring } from '../../lib/motion';
import { useStore } from '../../lib/store';
import type { Page } from '../../lib/types';
import { t } from '../../lib/i18n';

/** 导航展开、收成一列图标时的宽度 */
export const SIDEBAR = { wide: 220, slim: 44 };

type Target = Page | 'history';

/** 左边的导航，直接放在窗口底色上。窗口窄时收成一列图标 */
export function Sidebar() {
  const scan = useStore((s) => s.scan);
  const page = useStore((s) => s.page);
  const view = useStore((s) => s.view);
  const history = useStore((s) => s.history);
  const rescan = useStore((s) => s.rescan);
  const refreshing = useStore((s) => s.refreshing);
  const slim = useNarrow();

  const current: Target = view === 'history' ? 'history' : page;
  const nav = useRef<HTMLElement>(null);
  const slide = useSlide(nav, '.nav-item', current);
  const counts = useMemo(() => {
    const items = scan?.items ?? [];
    return Object.fromEntries((['all', ...SCENES.map((s) => s.id)] as Page[]).map((p) => [p, items.filter((i) => inPage(i, p)).length]));
  }, [scan]);
  const last = history.find((h) => h.kind !== 'detected' && h.kind !== 'baseline') ?? history.at(-1);

  const go = (to: Target) => {
    const s = useStore.getState();
    if (to === 'history') s.setView('history');
    else s.setPage(to);
  };
  const order: Target[] = ['all', ...SCENES.map((s) => s.id), 'history'];
  const item = (id: Target, icon: IconName, label: string, extra?: ReactNode, tip?: string) => (
    <NavItem key={id} id={id} icon={icon} label={label} on={current === id} slide={slide} slim={slim} onClick={() => go(id)} tip={tip}>
      {extra}
    </NavItem>
  );
  const count = (p: Page) => (scan ? <span className="tabular text-[12px]">{counts[p]}</span> : null);
  const status = !scan ? t('正在扫描…') : refreshing ? t('正在刷新…') : t('扫描于 {time}', { time: relTime(scan.scannedAt) });

  return (
    <motion.nav
      ref={nav}
      className="relative isolate flex min-h-0 flex-none flex-col overflow-hidden pt-1"
      initial={false}
      animate={{ width: slim ? SIDEBAR.slim : SIDEBAR.wide }}
      transition={spring.page}
      aria-label={t('导航')}
      onKeyDown={(e) => {
        if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
        e.preventDefault();
        e.stopPropagation();
        const next = order[(order.indexOf(current) + (e.key === 'ArrowDown' ? 1 : -1) + order.length) % order.length];
        go(next);
        e.currentTarget.querySelector<HTMLElement>(`[data-scene="${next}"]`)?.focus();
      }}
    >
      <div className="flex flex-col gap-0.5">
        {item('all', 'stack', t('全部软件'), count('all'))}
      </div>
      <Head slim={slim}>{t('右键的位置')}</Head>
      <div className="flex flex-col gap-0.5">{SCENES.filter((s) => !s.submenu).map((s) => item(s.id, s.icon, s.label, count(s.id)))}</div>
      <Head slim={slim}>{t('子菜单')}</Head>
      <div className="flex flex-col gap-0.5">{SCENES.filter((s) => s.submenu).map((s) => item(s.id, s.icon, s.label, count(s.id)))}</div>

      <div className="min-h-3 flex-1" />

      {item('history', 'history', t('快照'), last && <span className="text-[12px]">{relTime(last.time)}</span>, `${MOD} H`)}
      <div className="mt-0.5 flex h-[34px] flex-none items-center text-[12px]" style={{ color: 'var(--faint)' }}>
        <Tooltip label={slim ? `${t('重新扫描')} · ${status}` : t('重新扫描')} hint="F5" side="right">
          <button
            type="button"
            aria-label={t('重新扫描')}
            className="icon-btn flex h-[34px] w-11 flex-none items-center justify-center rounded-lg"
            onClick={() => void rescan()}
            disabled={!scan || refreshing}
          >
            <span className={`flex ${refreshing ? 'animate-spin' : ''}`} style={{ animationDuration: '1.1s' }}>
              <Icon name="refresh" size={14} strokeWidth={2} />
            </span>
          </button>
        </Tooltip>
        <Fold slim={slim}>
          <span className="truncate">{status}</span>
        </Fold>
      </div>
    </motion.nav>
  );
}

/** 收成一列图标时淡出的文字 */
function Fold({ slim, children, className = '' }: { slim: boolean; children: ReactNode; className?: string }) {
  return (
    <motion.span className={`flex min-w-0 flex-1 items-center ${className}`} initial={false} animate={{ opacity: slim ? 0 : 1 }} transition={fade(slim ? 0.12 : 0.26, slim ? 0 : 0.08)} aria-hidden={slim || undefined}>
      {children}
    </motion.span>
  );
}

function Head({ slim, children }: { slim: boolean; children: string }) {
  return (
    <div className="relative mt-3 flex h-7 flex-none items-center pl-3.5 text-[11px] font-medium" style={{ color: 'var(--faint)' }}>
      <Fold slim={slim} className="whitespace-nowrap">
        {children}
      </Fold>
      <motion.span className="absolute top-1/2 left-3 h-px w-5" style={{ background: 'var(--border-strong)' }} initial={false} animate={{ opacity: slim ? 1 : 0 }} transition={fade(0.2)} />
    </div>
  );
}

function NavItem({ id, icon, label, on, slide, slim, onClick, tip, children }: { id: Target; icon: IconName; label: string; on: boolean; slide: Slide; slim: boolean; onClick: () => void; tip?: string; children?: ReactNode }) {
  return (
    <Tooltip label={label} hint={tip} side="right" disabled={!slim && !tip}>
      <button
        data-scene={id}
        type="button"
        aria-label={label}
        aria-current={on ? 'page' : undefined}
        tabIndex={on ? 0 : -1}
        onClick={onClick}
        className="nav-item focus-inset relative flex h-[34px] w-full flex-none items-center rounded-[9px]"
        style={{ color: on ? 'var(--text)' : 'var(--sub)' }}
      >
        {on && <Thumb slide={slide} className="rounded-[9px]" style={{ background: 'var(--nav-sel)', boxShadow: 'var(--nav-shadow)' }} />}
        <span className="relative flex w-11 flex-none justify-center">
          <Icon name={icon} size={16} />
        </span>
        <Fold slim={slim} className="relative justify-between gap-2 pr-3">
          <span className={`truncate ${on ? 'font-medium' : ''}`}>{label}</span>
          <span className="flex flex-none items-center" style={{ color: 'var(--faint)' }}>
            {children}
          </span>
        </Fold>
      </button>
    </Tooltip>
  );
}
