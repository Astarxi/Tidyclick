import { AnimatePresence, motion } from 'motion/react';
import { useEffect, useRef, useState } from 'react';
import { Icon } from '../../components/Icon';
import { api } from '../../lib/api';
import { SCENES } from '../../lib/format';
import { away, easeOut, pose, spring } from '../../lib/motion';
import { useStore } from '../../lib/store';
import type { ProgramInfo, Scene } from '../../lib/types';
import { CUSTOM_SCENES } from './ItemList';
import { Reveal } from '../../components/Reveal';
import { Spinner } from '../../components/Spinner';
import { t, tr } from '../../lib/i18n';

const PLACES = SCENES.filter((s) => CUSTOM_SCENES.includes(s.id));

/** 添加一条“用某个程序打开” */
export function CustomDialog() {
  const dialog = useStore((s) => s.customDialog);
  const setDialog = useStore((s) => s.setCustomDialog);

  useEffect(() => {
    if (!dialog) return;
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && useStore.getState().setCustomDialog(null);
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [dialog]);

  return (
    <AnimatePresence>
      {dialog && (
        <motion.div key="custom" className="fixed inset-0 z-[55] flex items-start justify-center pt-[120px]">
          <motion.div
            className="scrim absolute inset-0"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1, transition: { duration: 0.3, ease: easeOut } }}
            exit={{ opacity: 0, transition: { duration: 0.18 } }}
            onClick={() => setDialog(null)}
          />
          <motion.div
            role="dialog"
            aria-modal="true"
            aria-labelledby="custom-title"
            className="relative w-[480px] max-w-[calc(100vw-32px)] rounded-2xl p-5"
            style={{ background: 'var(--float)', border: '1px solid var(--float-border)', boxShadow: 'var(--float-shadow)' }}
            initial={{ opacity: 0, transform: away(-8, 0.97) }}
            animate={{ opacity: 1, transform: pose(0), transition: { ...spring.pop, opacity: { duration: 0.2, ease: easeOut } } }}
            exit={{ opacity: 0, transform: away(0, 0.98), transition: { duration: 0.14 } }}
          >
            <Form initial={dialog.scenes} onClose={() => setDialog(null)} />
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}

function Form({ initial, onClose }: { initial: Scene[]; onClose: () => void }) {
  const addCustom = useStore((s) => s.addCustom);
  const showToast = useStore((s) => s.showToast);
  const [program, setProgram] = useState<string | null>(null);
  const [info, setInfo] = useState<ProgramInfo | null>(null);
  const [name, setName] = useState('');
  // 用户自己改过名字后，换程序时不再覆盖
  const [nameTouched, setNameTouched] = useState(false);
  const [scenes, setScenes] = useState<Scene[]>(initial.filter((s) => CUSTOM_SCENES.includes(s)));
  const [busy, setBusy] = useState(false);
  const [picking, setPicking] = useState(false);
  const pickRef = useRef<HTMLButtonElement>(null);
  const nameRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    pickRef.current?.focus();
  }, []);

  const pick = async () => {
    if (picking) return;
    setPicking(true);
    try {
      const path = await api.pickProgram();
      if (!path) return;
      setProgram(path);
      const i = await api.programInfo(path).catch(() => null);
      setInfo(i);
      const fallback = path.split(/[\\/]/).pop()!.replace(/\.exe$/i, '');
      if (!nameTouched) setName(t('用 {name} 打开', { name: i?.name || fallback }));
      requestAnimationFrame(() => nameRef.current?.select());
    } catch (e) {
      const msg = (e as { message?: string })?.message;
      showToast({ text: msg ? tr(msg) : String(e), tone: 'danger', duration: 6000 });
    } finally {
      setPicking(false);
    }
  };

  const ready = !!program && name.trim().length > 0 && scenes.length > 0;
  const submit = async () => {
    if (!ready || busy || !program) return;
    setBusy(true);
    const ok = await addCustom({ name: name.trim(), program, scenes });
    if (!ok) setBusy(false);
  };

  const toggleScene = (s: Scene) => setScenes((cur) => (cur.includes(s) ? cur.filter((x) => x !== s) : [...cur, s]));

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <div id="custom-title" className="text-[15px] font-semibold">
        {t('添加菜单项')}
      </div>
      <p className="m-0 mt-1 text-[12.5px] leading-relaxed" style={{ color: 'var(--sub)' }}>
        {t('在右键菜单里加一条“用某个程序打开”。只对你自己的账户生效，不需要管理员权限，马上就能看到；之后可以删除，也能在快照里撤销。')}
      </p>

      <Label>{t('程序')}</Label>
      <button
        ref={pickRef}
        type="button"
        onClick={() => void pick()}
        className="field flex h-11 w-full items-center gap-2.5 rounded-lg px-2.5 text-left"
        style={{ background: 'var(--sel)', border: '1px solid var(--border)' }}
      >
        <span className="flex h-7 w-7 flex-none items-center justify-center rounded-md" style={{ background: 'var(--panel)', color: 'var(--sub)' }}>
          {picking ? <Spinner size={14} /> : info?.icon ? <img src={info.icon} alt="" width={20} height={20} draggable={false} /> : <Icon name="openWith" size={15} />}
        </span>
        <span className="min-w-0 flex-1">
          {program ? (
            <>
              <span className="block truncate">{info?.name || program.split(/[\\/]/).pop()}</span>
              <span className="block truncate text-[11.5px]" style={{ color: 'var(--faint)' }}>
                {program}
              </span>
            </>
          ) : (
            <span style={{ color: 'var(--sub)' }}>{t('选择一个程序…')}</span>
          )}
        </span>
        {program && (
          <span className="flex-none text-[12px]" style={{ color: 'var(--accent-soft-text)' }}>
            {t('更换')}
          </span>
        )}
      </button>

      <Label htmlFor="custom-name">{t('菜单上显示的文字')}</Label>
      <input
        id="custom-name"
        ref={nameRef}
        value={name}
        maxLength={80}
        placeholder={t('比如：用 记事本 打开')}
        onChange={(e) => {
          setName(e.target.value);
          setNameTouched(true);
        }}
        className="field h-9 w-full rounded-lg px-3 outline-none"
        style={{ background: 'var(--sel)', border: '1px solid var(--border)', color: 'var(--text)' }}
      />

      <Label>{t('出现在')}</Label>
      <div className="flex flex-wrap gap-1.5" role="group" aria-label={t('出现在')}>
        {PLACES.map((p) => {
          const on = scenes.includes(p.id);
          return (
            <button
              key={p.id}
              type="button"
              aria-pressed={on}
              onClick={() => toggleScene(p.id)}
              className="chip-btn flex h-[30px] items-center gap-1.5 rounded-full px-2.5 text-[12.5px]"
            >
              <Icon name={on ? 'check' : p.icon} size={14} strokeWidth={on ? 2.2 : 1.8} />
              {p.label}
            </button>
          );
        })}
      </div>
      <Reveal show={scenes.includes('background')}>
        <p className="m-0 pt-2 text-[12px]" style={{ color: 'var(--faint)' }}>
          {t('在空白处使用时，程序打开的是当前所在的文件夹。')}
        </p>
      </Reveal>

      <div className="mt-5 flex justify-end gap-2">
        <button type="button" onClick={onClose} disabled={busy} className="btn-ghost h-8 rounded-full px-3.5">
          {t('取消')}
        </button>
        <button type="submit" disabled={!ready || busy} aria-busy={busy} className="btn-primary flex h-8 items-center gap-2 rounded-full px-3.5">
          {busy && <Spinner size={13} />}
          {t('添加')}
        </button>
      </div>
    </form>
  );
}

function Label({ children, htmlFor }: { children: React.ReactNode; htmlFor?: string }) {
  return (
    <label htmlFor={htmlFor} className="mt-4 mb-1.5 block text-[12px] font-medium" style={{ color: 'var(--faint)' }}>
      {children}
    </label>
  );
}
