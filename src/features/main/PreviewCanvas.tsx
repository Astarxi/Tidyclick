import { motion, useSpring, useTransform } from 'motion/react';
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { Icon } from '../../components/Icon';
import { Tooltip } from '../../components/Tooltip';
import { t } from '../../lib/i18n';
import { boardAt, clampPan, clampZoom, fitView, settles, wheelPixels, zoomAt, ZOOM_STEP, type Corner, type Inset, type Size, type View } from './canvasView';

interface Props {
  children: ReactNode;
  /** 贴在底板上、菜单缩小时不跟着缩的东西（被右键的图标）。它的左上角就是内容的左上角 */
  pinned?: ReactNode;
  /** 菜单左上角在内容里的位置：缩放时这一点不动 */
  corner: Corner;
  /** 换了一份菜单（场景）时变化：画布直接回到放得下的大小 */
  fitKey: string;
  /** 同一份菜单展开、收起（“显示更多选项”）时变化：也回到放得下的大小，但是和菜单的高度一起滑过去 */
  turnKey: string;
  /** 浮在画布上、不跟着缩放的东西（比如右下角的 Shift 按钮） */
  overlay?: ReactNode;
  /** 上面、下面被挡住的高度：菜单放在中间露出来的地方 */
  inset: Inset;
  /** 选中的那一行在内容里的位置：地方不够时优先让它看得见 */
  focusY?: number;
}

const size = (el: HTMLElement | null): Size => (el ? { w: el.clientWidth, h: el.clientHeight } : { w: 0, h: 0 });
/** 光斑跟着鼠标走的弹簧：稍稍落在后面，不来回晃 */
const GLOW = { stiffness: 170, damping: 26, mass: 0.7 };
/** 光斑的半径，和 .dot-glow 的大小一致 */
const GLOW_R = 190;
const natural = (el: HTMLElement | null): Size => (el ? { w: el.offsetWidth, h: el.offsetHeight } : { w: 0, h: 0 });
/**
 * 预览用的无限画布：菜单整张摆在上面，不用滚动条。
 * - 默认缩放到刚好放得下（放得下就 100%）；菜单变长变短时跟着调整，直到用户自己动过。
 * - 拖动平移；滚轮上下移动，Shift+滚轮左右移动；Ctrl+滚轮或触控板捏合以指针为中心缩放。
 * - 左下角放大、缩小、比例按钮；点比例或双击画布放回原位。键盘 + - 0 同样可用。
 */
export function PreviewCanvas({ children, pinned, corner, fitKey, turnKey, overlay, inset, focusY }: Props) {
  const stage = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const [view, setViewState] = useState<View>({ x: 0, y: 0, s: 1, k: 1 });
  // 点按钮、按键、双击，以及详情卡片升起时，滑过去；打开、换菜单、滚轮、拖动都直接到位，不让用户看到画布自己缩一下
  const [smooth, setSmooth] = useState(false);
  // 滚轮、拖动的回调里要拿最新的视图
  const viewRef = useRef(view);
  const setView = useCallback((next: View, animate = false) => {
    const was = viewRef.current;
    // 已经在那里了就不动。刚直接到位、还没画出来时再说一次“滑过去”，浏览器会从旧位置滑起
    if (animate && was.x === next.x && was.y === next.y && was.s === next.s && was.k === next.k) return;
    viewRef.current = next;
    setSmooth(animate);
    setViewState(next);
  }, []);
  const insetRef = useRef(inset);
  insetRef.current = inset;
  const focusRef = useRef(focusY);
  focusRef.current = focusY;
  const cornerRef = useRef(corner);
  cornerRef.current = corner;
  const best = useCallback(() => fitView(size(stage.current), natural(content.current), insetRef.current, focusRef.current, cornerRef.current), []);
  // 用户自己缩放、拖动过之后，内容再变也不自动调整
  const moved = useRef(false);
  const [dragging, setDragging] = useState(false);
  // 滚轮、拖动的过程中把菜单提成单独的图层，移动起来顺；停下后撤掉，浏览器按当前比例重新绘制文字和图标。
  // 一直提着的话，它会把 100% 时画好的图拉大，放大后就发虚。
  const [moving, setMoving] = useState(false);
  const movingT = useRef<number | undefined>(undefined);
  const nudge = useCallback(() => {
    setMoving(true);
    window.clearTimeout(movingT.current);
    movingT.current = window.setTimeout(() => setMoving(false), 200);
  }, []);
  useEffect(() => () => window.clearTimeout(movingT.current), []);

  const fit = useCallback(
    (animate = false) => {
      moved.current = false;
      setView(best(), animate);
    },
    [setView, best],
  );

  const apply = useCallback(
    (next: View, animate = false) => {
      moved.current = true;
      setView(clampPan(next, size(stage.current), natural(content.current)), animate);
    },
    [setView],
  );

  // 换了一份菜单：画出来之前直接放回原位。只是展开、收起时滑过去
  const lastFit = useRef('');
  useLayoutEffect(() => {
    fit(lastFit.current === fitKey);
    lastFit.current = fitKey;
  }, [fitKey, turnKey, fit]);

  // 菜单变长变短、换了选中项：差得不多就留在原处，差得多了才滑过去。
  // 关掉一项时菜单只短一行，整张跟着缩放、挪动，反而看不清是哪一行没了
  const settle = useCallback(() => {
    const next = best();
    if (!settles(viewRef.current, next)) setView(next, true);
  }, [setView, best]);

  // 详情卡片升起、收起时，菜单跟着挪到露出来的地方
  const first = useRef(true);
  useEffect(() => {
    if (!first.current && !moved.current) fit(true);
  }, [inset.top, inset.bottom, fit]);
  useEffect(() => {
    if (!first.current && !moved.current) settle();
    first.current = false;
  }, [focusY, settle]);

  // 菜单内容一换就在画出来之前放好，第一帧就是对的大小（ResizeObserver 要晚一帧）
  const lastSize = useRef<Size>({ w: 0, h: 0 });
  const onContent = useCallback(() => {
    const was = lastSize.current;
    const ct = natural(content.current);
    if (ct.w === was.w && ct.h === was.h) return;
    lastSize.current = ct;
    if (moved.current) setView(clampPan(viewRef.current, size(stage.current), ct));
    else if (was.h) settle();
    else fit();
  }, [fit, settle, setView]);
  useLayoutEffect(onContent);

  // 画布大小变了：没被用户动过就重新放好，动过就只保证别跑出视野
  useEffect(() => {
    const onStage = () => (moved.current ? setView(clampPan(viewRef.current, size(stage.current), natural(content.current))) : fit());
    const a = new ResizeObserver(onStage);
    const b = new ResizeObserver(onContent);
    if (stage.current) a.observe(stage.current);
    if (content.current) b.observe(content.current);
    return () => {
      a.disconnect();
      b.disconnect();
    };
  }, [fit, onContent, setView]);

  // 滚轮要拦下浏览器的默认行为，React 的 onWheel 是被动监听，只能自己挂
  useEffect(() => {
    const el = stage.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      nudge();
      const r = el.getBoundingClientRect();
      const dx = wheelPixels(e.deltaX, e.deltaMode, r.height);
      const dy = wheelPixels(e.deltaY, e.deltaMode, r.height);
      const v = viewRef.current;
      if (e.ctrlKey || e.metaKey) {
        apply(zoomAt(v, v.s * Math.exp(-dy * 0.0015), e.clientX - r.left, e.clientY - r.top));
      } else if (e.shiftKey && !dx) {
        apply({ ...v, x: v.x - dy });
      } else {
        apply({ ...v, x: v.x - dx, y: v.y - dy });
      }
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, [apply, nudge]);

  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if ((e.button !== 0 && e.button !== 1) || (e.target as HTMLElement).closest('[data-canvas-ui]')) return;
    const el = stage.current!;
    const x0 = e.clientX;
    const y0 = e.clientY;
    const v0 = viewRef.current;
    let started = false;
    const move = (ev: PointerEvent) => {
      const dx = ev.clientX - x0;
      const dy = ev.clientY - y0;
      if (!started && Math.hypot(dx, dy) < 3) return;
      if (!started) {
        started = true;
        // 真的拖起来了才接管鼠标：一开始就接管的话，点菜单里的项会收不到点击
        el.setPointerCapture(e.pointerId);
        setDragging(true);
        window.clearTimeout(movingT.current);
        setMoving(true);
      }
      apply({ ...v0, x: v0.x + dx, y: v0.y + dy });
    };
    const up = () => {
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', up);
      el.removeEventListener('pointercancel', up);
      setDragging(false);
      setMoving(false);
    };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
    el.addEventListener('pointercancel', up);
  };

  const zoomBy = (k: number) => {
    const { w, h } = size(stage.current);
    const v = viewRef.current;
    apply(zoomAt(v, clampZoom(v.s * k), w / 2, h / 2), true);
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.ctrlKey || e.metaKey || e.altKey || (e.target as HTMLElement).closest('[data-canvas-ui]')) return;
    if (e.key === '+' || e.key === '=') zoomBy(ZOOM_STEP);
    else if (e.key === '-' || e.key === '_') zoomBy(1 / ZOOM_STEP);
    else if (e.key === '0') fit(true);
    else return;
    e.preventDefault();
  };

  // 点阵平时很淡，只有一片光斑里的点亮起来：鼠标在画布上时光斑跟着走，离开后回到菜单背后
  const home = { x: view.x + (natural(content.current).w * view.s) / 2, y: view.y + (natural(content.current).h * view.s) / 2 };
  const following = useRef(false);
  const glowX = useSpring(home.x, GLOW);
  const glowY = useSpring(home.y, GLOW);
  const glowBack = { x: useTransform(glowX, (v) => GLOW_R - v), y: useTransform(glowY, (v) => GLOW_R - v) };
  useEffect(() => {
    // 菜单只短了一行时不用挪：看不出来，还要白白多动几十帧
    if (following.current || Math.hypot(home.x - glowX.get(), home.y - glowY.get()) < 24) return;
    glowX.set(home.x);
    glowY.set(home.y);
  }, [home.x, home.y, glowX, glowY]);
  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.pointerType === 'touch') return;
    const r = e.currentTarget.getBoundingClientRect();
    following.current = true;
    glowX.set(e.clientX - r.left);
    glowY.set(e.clientY - r.top);
  };
  const onPointerLeave = () => {
    following.current = false;
    glowX.set(home.x);
    glowY.set(home.y);
  };

  const ease = (props: string[]) => (smooth ? props.map((p) => `${p} .48s var(--spring-height)`).join(', ') : 'none');
  const pct = `${Math.round(view.s * 100)}%`;
  // 点阵和被右键的图标是底板：用户拖动、缩放时跟着动，菜单自己缩小时不动
  const board = boardAt(view, corner);
  const dots = {
    backgroundPosition: `${board.x}px ${board.y}px`,
    backgroundSize: `${16 * view.k}px ${16 * view.k}px`,
    transition: ease(['background-position', 'background-size']),
  };

  return (
    <div
      ref={stage}
      tabIndex={0}
      role="region"
      aria-label={t('菜单预览画布：拖动移动，Ctrl+滚轮缩放，双击放回原位')}
      className="preview-canvas absolute inset-0 touch-none overflow-hidden rounded-[inherit] select-none"
      data-dragging={dragging}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerLeave={onPointerLeave}
      onDoubleClick={(e) => !(e.target as HTMLElement).closest('[data-canvas-ui], [data-live="true"]') && fit(true)}
      onKeyDown={onKeyDown}
    >
      {/* 点和光斑各在自己的图层里，它们动的时候不用连菜单一起重画 */}
      <div aria-hidden="true" className="dot-grid pointer-events-none absolute inset-0 will-change-transform" style={dots} />
      <motion.div aria-hidden="true" className="dot-glow pointer-events-none absolute will-change-transform" style={{ top: -GLOW_R, left: -GLOW_R, x: glowX, y: glowY }}>
        <motion.div className="absolute inset-0 will-change-transform" style={{ ...dots, ...glowBack, width: '100vw', height: '100vh' }} />
      </motion.div>
      <div
        className="absolute top-0 left-0 origin-top-left"
        style={{ transform: `translate(${board.x}px, ${board.y}px) scale(${view.k})`, transition: ease(['transform']), willChange: moving ? 'transform' : 'auto' }}
      >
        {pinned}
      </div>
      <div
        className="absolute top-0 left-0 origin-top-left"
        style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.s})`, transition: ease(['transform']), willChange: moving ? 'transform' : 'auto' }}
      >
        <div ref={content} className="w-max">
          {children}
        </div>
      </div>

      <div data-canvas-ui className="canvas-zoom absolute bottom-3 left-3 flex h-7 items-center rounded-full p-0.5 text-[12px]">
        <Tooltip label={t('缩小')} hint="−" side="top">
          <button type="button" className="canvas-zoom-btn" aria-label={t('缩小')} onClick={() => zoomBy(1 / ZOOM_STEP)}>
            <Icon name="zoomOut" size={14} />
          </button>
        </Tooltip>
        <Tooltip label={t('放回原位（也可以双击画布）')} hint="0" side="top">
          <button type="button" className="canvas-zoom-btn tabular w-11" aria-label={t('放回原位（当前 {pct}）', { pct })} onClick={() => fit(true)}>
            {pct}
          </button>
        </Tooltip>
        <Tooltip label={t('放大')} hint="+" side="top">
          <button type="button" className="canvas-zoom-btn" aria-label={t('放大')} onClick={() => zoomBy(ZOOM_STEP)}>
            <Icon name="zoomIn" size={14} />
          </button>
        </Tooltip>
      </div>
      {overlay && <div data-canvas-ui>{overlay}</div>}
    </div>
  );
}
