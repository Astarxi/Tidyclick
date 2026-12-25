import { AnimatePresence, motion } from 'motion/react';
import { useEffect, useRef } from 'react';
import { Icon } from '../../components/Icon';
import { SwapText } from '../../components/Reveal';
import { Segmented } from '../../components/Segmented';
import { Switch } from '../../components/Switch';
import { Spinner } from '../../components/Spinner';
import { away, easeOut, pose, spring } from '../../lib/motion';
import type { LangPref } from '../../lib/i18n';
import { api, MENU_SETTINGS } from '../../lib/api';
import { useStore, type ThemePref } from '../../lib/store';
import type { IconName } from '../../lib/icons';
import { t, tr } from '../../lib/i18n';

export function SettingsPopover() {
  const open = useStore((s) => s.settingsOpen);
  const setOpen = useStore((s) => s.setSettings);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: PointerEvent) => {
      const el = e.target as HTMLElement;
      if (ref.current?.contains(el) || el.closest('[data-icon="settings"]')) return;
      setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false);
    window.addEventListener('pointerdown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('pointerdown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [open, setOpen]);

  // 对齐打开它的那个按钮：右边有没有窗口按钮，位置不一样
  const anchor = open ? document.querySelector('[data-icon="settings"]')?.getBoundingClientRect() : undefined;
  const right = anchor ? Math.max(8, window.innerWidth - anchor.right) : 8;

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          ref={ref}
          role="dialog"
          aria-label={t('设置')}
          className="fixed top-[46px] z-40 max-h-[calc(100vh-54px)] w-[320px] origin-top-right overflow-y-auto rounded-[22px]"
          style={{ right, background: 'var(--float)', border: '1px solid var(--float-border)', boxShadow: 'var(--float-shadow)' }}
          initial={{ opacity: 0, transform: away(-6, 0.96) }}
          animate={{ opacity: 1, transform: pose(0), transition: { ...spring.pop, opacity: { duration: 0.2, ease: easeOut } } }}
          exit={{ opacity: 0, transform: away(-4, 0.98), transition: { duration: 0.14, ease: easeOut } }}
        >
          <Body />
        </motion.div>
      )}
    </AnimatePresence>
  );
}

function Body() {
  const theme = useStore((s) => s.theme);
  const setTheme = useStore((s) => s.setTheme);
  const autoRestart = useStore((s) => s.autoRestart);
  const setAutoRestart = useStore((s) => s.setAutoRestart);
  const scan = useStore((s) => s.scan);
  const pendingClassic = useStore((s) => s.pendingClassic);
  const setPendingClassic = useStore((s) => s.setPendingClassic);
  const requestRestart = useStore((s) => s.requestRestart);
  const restarting = useStore((s) => s.restarting);
  const checkUpdates = useStore((s) => s.checkUpdates);
  const setCheckUpdates = useStore((s) => s.setCheckUpdates);
  const update = useStore((s) => s.update);
  const langPref = useStore((s) => s.langPref);
  const setLang = useStore((s) => s.setLang);

  const showToast = useStore((s) => s.showToast);

  const classic = pendingClassic ?? scan?.classicMenu ?? false;
  const openPage = (path: string) => open(`https://github.com/Astarxi/Tidyclick${path}`);
  const open = (url: string) =>
    void api.openUrl(url).catch((e: { message?: string }) => showToast({ text: tr(e?.message ?? String(e)), tone: 'danger', duration: 6000 }));

  return (
    <div className="flex flex-col">
      <Section title={t('外观与语言')}>
        <div className="grid grid-cols-[auto_1fr] items-center gap-x-4 gap-y-2">
          <span>{t('外观')}</span>
          <Segmented<ThemePref>
            label={t('外观')}
            size="md"
            stretch
            value={theme}
            onChange={setTheme}
            options={[
              { value: 'system', label: t('跟随系统') },
              { value: 'dark', label: t('深色') },
              { value: 'light', label: t('浅色') },
            ]}
          />
          <span>{t('语言')}</span>
          <Segmented<LangPref>
            label={t('语言')}
            size="md"
            stretch
            value={langPref}
            onChange={setLang}
            options={[
              { value: 'system', label: t('跟随系统') },
              { value: 'zh', label: '中文' },
              { value: 'en', label: 'English' },
            ]}
          />
        </div>
      </Section>
      <div className="h-px" style={{ background: 'var(--float-border)' }} />
      <Section title={t('右键菜单')}>
        {scan?.os.win11 !== false && (
          <Row
            title={t('Win11 默认显示经典菜单')}
            sub={pendingClassic !== null ? t('已加入待应用的改动') : scan?.classicLapsed ? t('Windows 更新换了新的右键菜单，以前的设置不够用了。重新打开就会补上') : t('右键直接出现完整的旧式菜单')}
            control={<Switch checked={classic} onChange={setPendingClassic} label={t('Win11 默认显示经典菜单')} />}
          />
        )}
        <Row
          title={t('应用后自动重启资源管理器')}
          sub={t('有打开的文件夹窗口时会先问你')}
          control={<Switch checked={autoRestart} onChange={setAutoRestart} label={t('应用后自动重启资源管理器')} />}
        />
        {scan?.newMenu && (
          <button type="button" onClick={() => open(MENU_SETTINGS)} className="btn-ghost -mx-2.5 flex items-center gap-2 rounded-[14px] px-2.5 py-1.5 text-left">
            <span className="min-w-0 flex-1">
              <span className="block">{t('Windows 设置里的右键菜单页面')}</span>
              <span className="mt-0.5 block text-[12px]" style={{ color: 'var(--faint)' }}>
                {t('“打印”“创建快捷方式”这些 Windows 自己的项，在那里增减')}
              </span>
            </span>
            <span style={{ color: 'var(--sub)' }}>
              <Icon name="open" size={14} strokeWidth={2} />
            </span>
          </button>
        )}
        <button
          type="button"
          disabled={restarting}
          onClick={() => void requestRestart()}
          className="btn-ghost -mx-2.5 flex h-9 items-center gap-2 rounded-full px-2.5 text-left"
        >
          <span style={{ color: 'var(--sub)' }}>{restarting ? <Spinner size={14} /> : <Icon name="refresh" size={14} strokeWidth={2} />}</span>
          <span className="flex-1">{restarting ? t('正在重启资源管理器…') : t('立即重启资源管理器')}</span>
        </button>
      </Section>
      <div className="h-px" style={{ background: 'var(--float-border)' }} />
      <Section title={t('更新与反馈')}>
        <Row
          title={t('打开时检查新版本')}
          sub={update ? t('{version} 已发布', { version: update.version }) : t('只向 GitHub 查询版本号，一天最多一次')}
          control={<Switch checked={checkUpdates} onChange={setCheckUpdates} label={t('打开时检查新版本')} />}
        />
        <div className="grid grid-cols-2 gap-1.5">
          <Link icon="pen" label={t('反馈问题')} onClick={() => openPage('/issues')} />
          <Link icon="code" label={t('项目主页')} onClick={() => openPage('')} />
        </div>
      </Section>
      <div className="h-px" style={{ background: 'var(--float-border)' }} />
      <div className="flex items-center justify-between px-4 py-3 text-[12px]" style={{ color: 'var(--faint)' }}>
        <span>Tidyclick {__APP_VERSION__}</span>
        <span>
          {!scan ? '' : scan.actingFor ? t('管理员 · 改的是 {name} 的菜单', { name: scan.actingFor }) : scan.elevated ? t('管理员模式') : t('普通权限')}
        </span>
      </div>
    </div>
  );
}

function Link({ icon, label, onClick }: { icon: IconName; label: string; onClick: () => void }) {
  return (
    <button type="button" onClick={onClick} className="btn-ghost flex h-9 items-center justify-center gap-2 rounded-full px-2.5">
      <span style={{ color: 'var(--sub)' }}>
        <Icon name={icon} size={14} strokeWidth={2} />
      </span>
      {label}
    </button>
  );
}

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="flex flex-col gap-2 px-4 pt-3.5 pb-3.5">
      <div className="text-[11px] font-medium tracking-[.04em]" style={{ color: 'var(--faint)' }}>
        {title}
      </div>
      {children}
    </div>
  );
}

function Row({ title, sub, control }: { title: string; sub: string; control: React.ReactNode }) {
  return (
    <div className="flex items-center gap-3 py-1.5">
      <div className="min-w-0 flex-1">
        <div>{title}</div>
        <div className="mt-0.5 text-[12px]" style={{ color: 'var(--faint)' }}>
          <SwapText text={sub} />
        </div>
      </div>
      {control}
    </div>
  );
}
