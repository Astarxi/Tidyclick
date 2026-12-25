import { AnimatePresence, motion } from 'motion/react';
import { cloneElement, useRef, useState, type ReactElement } from 'react';
import { createPortal } from 'react-dom';
import { byKeys } from '../lib/keynav';
import { away, fade, pose, spring } from '../lib/motion';

interface Props {
  label: string;
  hint?: string;
  side?: 'bottom' | 'top' | 'right';
  /** 长说明：限宽换行，不排成一行 */
  wide?: boolean;
  /** 暂时不要提示（比如文字本来就看得见） */
  disabled?: boolean;
  children: ReactElement<React.HTMLAttributes<HTMLElement>>;
}

/** 自绘提示气泡，代替原生 title。悬停 450ms 后出现，键盘聚焦时立即出现。 */
export function Tooltip({ label, hint, side = 'bottom', wide, disabled, children }: Props) {
  const [pos, setPos] = useState<{ x: number; y: number } | null>(null);
  const t = useRef<number | undefined>(undefined);

  const show = (el: HTMLElement, delay: number) => {
    window.clearTimeout(t.current);
    if (disabled) return;
    t.current = window.setTimeout(() => {
      const r = el.getBoundingClientRect();
      if (side === 'right') return setPos({ x: r.right + 8, y: r.top + r.height / 2 });
      // 靠近窗口边上时往里收，长说明不会伸到窗口外面
      const half = wide ? 140 : 0;
      const x = Math.min(Math.max(r.left + r.width / 2, half + 8), window.innerWidth - half - 8);
      setPos({ x, y: side === 'bottom' ? r.bottom + 8 : r.top - 8 });
    }, delay);
  };
  const hide = () => {
    window.clearTimeout(t.current);
    setPos(null);
  };

  const child = cloneElement(children, {
    onPointerEnter: (e: React.PointerEvent<HTMLElement>) => {
      children.props.onPointerEnter?.(e);
      show(e.currentTarget, 450);
    },
    onPointerLeave: (e: React.PointerEvent<HTMLElement>) => {
      children.props.onPointerLeave?.(e);
      hide();
    },
    onPointerDown: (e: React.PointerEvent<HTMLElement>) => {
      children.props.onPointerDown?.(e);
      hide();
    },
    onFocus: (e: React.FocusEvent<HTMLElement>) => {
      children.props.onFocus?.(e);
      if (byKeys()) show(e.currentTarget, 0);
    },
    onBlur: (e: React.FocusEvent<HTMLElement>) => {
      children.props.onBlur?.(e);
      hide();
    },
  });

  return (
    <>
      {child}
      {createPortal(
        <AnimatePresence>
          {pos && (
            <div
              key="tip"
              className="pointer-events-none fixed z-[100]"
              style={{ left: pos.x, top: pos.y, transform: side === 'right' ? 'translate(0, -50%)' : `translate(-50%, ${side === 'top' ? '-100%' : '0'})` }}
            >
              <motion.div
                role="tooltip"
                className={`flex items-center gap-2 text-[12px] ${wide ? 'w-[280px] rounded-lg px-3 py-2 leading-relaxed whitespace-pre-line' : 'rounded-md px-2 py-[5px] whitespace-nowrap'}`}
                style={{
                  background: 'var(--toast)',
                  color: 'var(--text)',
                  border: '1px solid var(--float-border)',
                  boxShadow: '0 8px 24px rgba(0,0,0,.24)',
                }}
                initial={{ opacity: 0, transform: away(side === 'bottom' ? -4 : side === 'top' ? 4 : 0, 0.96, side === 'right' ? -4 : 0) }}
                animate={{ opacity: 1, transform: pose(0), transition: { ...spring.pop, opacity: fade(0.16) } }}
                exit={{ opacity: 0, transform: away(0, 0.98), transition: fade(0.12) }}
              >
                {label}
                {hint && <span className="kbd">{hint}</span>}
              </motion.div>
            </div>
          )}
        </AnimatePresence>,
        document.body,
      )}
    </>
  );
}
