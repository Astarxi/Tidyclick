import { animate, motion, useMotionValue, useReducedMotion, useTransform, type MotionValue } from 'motion/react';
import { useLayoutEffect, useRef, type CSSProperties, type RefObject } from 'react';
import { spring } from '../lib/motion';

type Side = 'left' | 'right' | 'top' | 'bottom';
/** 底块四条边离选中项各边多远；停下来时全是 0 */
export type Slide = Record<Side, MotionValue<number>>;

/** 弹过头碰到最边上的选项时，底块最多压扁这么多 */
const SQUASH = 4;

/** 两头不能越过 room（到最边上选项的距离）：先碰到的一头停住，另一头稍微压过来一点再弹回去 */
function hold(a: number, b: number, room: readonly [number, number]): [number, number] {
  const pastA = Math.max(0, -room[0] - a);
  const pastB = Math.max(0, -room[1] - b);
  return [a + pastA - Math.max(0, pastB - SQUASH), b + pastB - Math.max(0, pastA - SQUASH)];
}

/**
 * 选中项底下的滑块：换了选中项，从上一项滑到这一项。
 *
 * 底块就放在选中项里面，停下来时四边都贴着它，所以窗口变大、面板变宽、列表滚动时只会跟着选中项走，
 * 不会跑出来。以前用 Motion 的 layoutId：它记的是在整个页面里的位置，面板一挪，底块就从旧位置滑过来。
 *
 * box：装着所有选项的元素；items：选项的选择器；value：选中了哪一项，变了才滑。
 */
export function useSlide(box: RefObject<HTMLElement | null>, items: string, value: unknown): Slide {
  const reduce = useReducedMotion();
  const left = useMotionValue(0);
  const right = useMotionValue(0);
  const top = useMotionValue(0);
  const bottom = useMotionValue(0);
  const room = useRef<{ x: [number, number]; y: [number, number] }>({ x: [0, 0], y: [0, 0] });
  const last = useRef<HTMLElement | null>(null);

  useLayoutEffect(() => {
    const from = last.current;
    const to = box.current?.querySelector('[data-thumb]')?.parentElement ?? null;
    last.current = to;
    if (!to || from === to) return;
    const raw: Slide = { left, right, top, bottom };
    if (!from?.isConnected || from.offsetParent !== to.offsetParent || reduce) {
      for (const v of Object.values(raw)) v.jump(0);
      return;
    }
    const a = edges(from);
    const b = edges(to);
    const all = [...box.current!.querySelectorAll<HTMLElement>(items)].map(edges);
    const far = (side: Side) => Math.max(0, ...all.map((e) => b[side] - e[side]));
    room.current = { x: [far('left'), far('right')], y: [far('top'), far('bottom')] };
    // 上一次还没滑完就又换了：从现在停在的地方接着滑
    for (const side of Object.keys(raw) as Side[]) {
      raw[side].jump(raw[side].get() + a[side] - b[side]);
      animate(raw[side], 0, spring.move);
    }
  }, [box, items, value, reduce, left, right, top, bottom]);

  const x = () => hold(left.get(), right.get(), room.current.x);
  const y = () => hold(top.get(), bottom.get(), room.current.y);
  return { left: useTransform(() => x()[0]), right: useTransform(() => x()[1]), top: useTransform(() => y()[0]), bottom: useTransform(() => y()[1]) };
}

/** 四条边往里量的位置：left、top 越大越靠里，right、bottom 取负号后也一样 */
function edges(e: HTMLElement): Record<Side, number> {
  return { left: e.offsetLeft, top: e.offsetTop, right: -(e.offsetLeft + e.offsetWidth), bottom: -(e.offsetTop + e.offsetHeight) };
}

/** 滑块本身。放在选中项里面；选中项要有 position: relative，装选项的元素要有 isolate，底块才在所有文字下面 */
export function Thumb({ slide, className, style }: { slide: Slide; className: string; style: CSSProperties }) {
  return <motion.span data-thumb aria-hidden="true" className={`absolute z-[-1] ${className}`} style={{ ...style, ...slide }} />;
}
