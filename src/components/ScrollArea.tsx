import { forwardRef, useCallback, useEffect, useImperativeHandle, useRef, useState, type CSSProperties, type ReactNode } from 'react';

interface Props {
  children: ReactNode;
  className?: string;
  viewportClassName?: string;
  viewportStyle?: CSSProperties;
  /** 底边上浮着的东西（改动条）盖住多高，没有时为 0：多留这么多，最后几行才滚得出来 */
  cover?: number;
  onScroll?: () => void;
}

interface Bar {
  need: boolean;
  h: number;
  top: number;
  atTop: boolean;
  atBottom: boolean;
}

/**
 * 自绘滚动区域。
 * - 默认隐藏；滚动时出现，停下 0.9 秒后淡出；鼠标在区域上时半透明。
 * - 平时 4px 宽，待在行和边框之间的空隙里；悬停或拖拽时变宽到 8px。可拖拽，点轨道平滑跳转。
 * - 贴着圆角的那一头要让开圆角，用 --bar-top、--bar-bottom 说离边多远。
 * - 上下边缘 12px 渐隐，只出现在还能继续滚的那一侧。
 */
export const ScrollArea = forwardRef<HTMLDivElement, Props>(function ScrollArea(
  { children, className = '', viewportClassName = '', viewportStyle, cover = 0, onScroll },
  ref,
) {
  const vp = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const barEl = useRef<HTMLDivElement>(null);
  useImperativeHandle(ref, () => vp.current!, []);

  const [bar, setBar] = useState<Bar>({ need: false, h: 0, top: 0, atTop: true, atBottom: true });
  const [visible, setVisible] = useState(false);
  const [drag, setDrag] = useState(false);
  const hideT = useRef<number | undefined>(undefined);
  const dragging = useRef(false);

  // 改动条一出来就多留地方；它走了以后，等滚到收掉也看不出来的位置再收，不然停在底部的列表会自己往下滑一截
  const [kept, setKept] = useState(cover);
  if (cover > kept) setKept(cover);
  const extra = kept - cover;

  const measure = useCallback(() => {
    const el = vp.current;
    if (!el) return;
    if (extra > 0) {
      // 按小数算：scrollHeight 是取整过的，差一点就会让列表动一像素
      const below = content.current!.getBoundingClientRect().bottom + parseFloat(getComputedStyle(el).paddingBottom) - el.getBoundingClientRect().bottom;
      if (below >= extra - 0.1) setKept((k) => k - extra);
    }
    const ch = el.clientHeight;
    const sh = el.scrollHeight;
    const need = sh > ch + 1;
    const track = barEl.current?.offsetHeight ?? ch;
    const h = need ? Math.max(32, (track * ch) / sh) : 0;
    const range = sh - ch;
    const top = need ? (el.scrollTop / range) * (track - h) : 0;
    const atTop = el.scrollTop <= 1;
    const atBottom = el.scrollTop >= range - 1;
    setBar((p) =>
      Math.abs(p.h - h) > 0.5 || Math.abs(p.top - top) > 0.5 || p.need !== need || p.atTop !== atTop || p.atBottom !== atBottom
        ? { need, h, top, atTop, atBottom }
        : p,
    );
  }, [extra]);

  useEffect(() => {
    measure();
    const ro = new ResizeObserver(measure);
    if (vp.current) ro.observe(vp.current);
    if (content.current) ro.observe(content.current);
    if (barEl.current) ro.observe(barEl.current);
    return () => {
      ro.disconnect();
      window.clearTimeout(hideT.current);
    };
  }, [measure]);

  const kick = () => {
    measure();
    setVisible(true);
    window.clearTimeout(hideT.current);
    hideT.current = window.setTimeout(() => {
      if (!dragging.current) setVisible(false);
    }, 900);
  };

  const onBarDown = (e: React.PointerEvent<HTMLDivElement>) => {
    const el = vp.current;
    const b = barEl.current;
    if (!el || !b || e.button !== 0) return;
    const r = b.getBoundingClientRect();
    const y = e.clientY - r.top;
    const range = el.scrollHeight - el.clientHeight;
    const track = b.offsetHeight - bar.h;
    if (y < bar.top || y > bar.top + bar.h) {
      el.scrollTo({ top: Math.max(0, Math.min(range, ((y - bar.h / 2) / track) * range)), behavior: 'smooth' });
      return;
    }
    e.preventDefault();
    b.setPointerCapture(e.pointerId);
    const y0 = e.clientY;
    const s0 = el.scrollTop;
    dragging.current = true;
    setDrag(true);
    const move = (ev: PointerEvent) => {
      el.scrollTop = s0 + ((ev.clientY - y0) * range) / track;
    };
    const up = () => {
      b.removeEventListener('pointermove', move);
      b.removeEventListener('pointerup', up);
      b.removeEventListener('pointercancel', up);
      dragging.current = false;
      setDrag(false);
      kick();
    };
    b.addEventListener('pointermove', move);
    b.addEventListener('pointerup', up);
    b.addEventListener('pointercancel', up);
  };

  return (
    <div className={`scroll-area relative min-h-0 ${className}`}>
      <div
        ref={vp}
        data-viewport
        className={`scroll-viewport absolute inset-0 ${viewportClassName}`}
        style={viewportStyle}
        data-fade-top={bar.need && !bar.atTop}
        data-fade-bottom={bar.need && !bar.atBottom}
        onScroll={() => {
          kick();
          onScroll?.();
        }}
      >
        <div ref={content}>
          {children}
          {kept > 0 && <div aria-hidden="true" style={{ height: kept }} />}
        </div>
      </div>
      <div ref={barEl} className="scroll-bar" data-need={bar.need} data-visible={visible || drag} onPointerDown={onBarDown} aria-hidden="true">
        <div className="scroll-thumb" data-drag={drag} style={{ height: bar.h, transform: `translateY(${bar.top}px)` }} />
      </div>
    </div>
  );
});
