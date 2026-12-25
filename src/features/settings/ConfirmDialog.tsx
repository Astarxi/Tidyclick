import { AnimatePresence, motion } from 'motion/react';
import { useEffect, useRef, useState } from 'react';
import { Icon } from '../../components/Icon';
import { away, easeOut, pose, spring } from '../../lib/motion';
import { useStore } from '../../lib/store';
import { Spinner } from '../../components/Spinner';
import { t } from '../../lib/i18n';

/** 需要用户确认的操作：重启资源管理器、覆盖在别处做的修改、关窗口时还有没应用的改动 */
export function ConfirmDialog() {
  const confirm = useStore((s) => s.confirm);
  const setConfirm = useStore((s) => s.setConfirm);
  const primary = useRef<HTMLButtonElement>(null);
  const [busy, setBusy] = useState(false);
  const close = () => !busy && setConfirm(null);

  useEffect(() => {
    if (!confirm) return;
    setBusy(false);
    primary.current?.focus();
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && useStore.getState().setConfirm(null);
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [confirm]);

  const run = async (f: () => void | Promise<void>) => {
    if (!confirm || busy) return;
    setBusy(true);
    try {
      await f();
    } finally {
      setBusy(false);
      setConfirm(null);
    }
  };

  const danger = confirm?.tone === 'danger';

  return (
    <AnimatePresence>
      {confirm && (
        <motion.div key="confirm" className="fixed inset-0 z-[60] flex items-start justify-center pt-[160px]">
          <motion.div
            className="scrim absolute inset-0"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1, transition: { duration: 0.3, ease: easeOut } }}
            exit={{ opacity: 0, transition: { duration: 0.18 } }}
            onClick={close}
          />
          <motion.div
            role="alertdialog"
            aria-modal="true"
            aria-labelledby="confirm-title"
            aria-describedby="confirm-body"
            className="relative w-[440px] rounded-2xl p-5"
            style={{ background: 'var(--float)', border: '1px solid var(--float-border)', boxShadow: 'var(--float-shadow)' }}
            initial={{ opacity: 0, transform: away(-8, 0.97) }}
            animate={{ opacity: 1, transform: pose(0), transition: { ...spring.pop, opacity: { duration: 0.2, ease: easeOut } } }}
            exit={{ opacity: 0, transform: away(0, 0.98), transition: { duration: 0.14 } }}
          >
            <div className="flex gap-3.5">
              <span
                className="flex h-9 w-9 flex-none items-center justify-center rounded-[10px]"
                style={danger ? { background: 'var(--danger-soft)', color: 'var(--danger-soft-text)' } : { background: 'var(--warning-soft)', color: 'var(--warning-soft-text)' }}
              >
                <Icon name={danger ? 'danger' : confirm.other ? 'warning' : 'refresh'} size={18} strokeWidth={1.75} />
              </span>
              <div className="min-w-0 flex-1">
                <div id="confirm-title" className="text-[15px] font-semibold">
                  {confirm.title}
                </div>
                <p id="confirm-body" className="m-0 mt-1.5 leading-relaxed" style={{ color: 'var(--sub)' }}>
                  {confirm.body}
                </p>
              </div>
            </div>
            <div className="mt-5 flex justify-end gap-2">
              {confirm.other && (
                <button type="button" onClick={() => void run(confirm.other!.run)} disabled={busy} className="btn-ghost mr-auto h-8 rounded-full px-3.5" style={{ color: 'var(--danger-soft-text)' }}>
                  {confirm.other.label}
                </button>
              )}
              <button type="button" onClick={close} disabled={busy} className="btn-ghost h-8 rounded-full px-3.5">
                {confirm.cancelLabel ?? (danger ? t('取消') : t('稍后'))}
              </button>
              <button
                ref={primary}
                type="button"
                onClick={() => void run(confirm.run)}
                disabled={busy}
                className={`${danger ? 'btn-danger' : 'btn-primary'} flex h-8 items-center gap-2 rounded-full px-3.5`}
              >
                {busy && <Spinner size={13} />}
                {confirm.confirmLabel}
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
