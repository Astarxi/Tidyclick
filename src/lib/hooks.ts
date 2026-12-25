import { useEffect, useLayoutEffect, useState, type RefObject } from 'react';

export function useMedia(query: string) {
  const [hit, setHit] = useState(() => matchMedia(query).matches);
  useEffect(() => {
    const mq = matchMedia(query);
    const on = () => setHit(mq.matches);
    on();
    mq.addEventListener('change', on);
    return () => mq.removeEventListener('change', on);
  }, [query]);
  return hit;
}

/** 窗口窄（比如贴靠到半屏）：导航收成一列图标 */
export const useNarrow = () => useMedia('(max-width: 1119px)');
/** 更窄：放不下预览，详情改成浮在列表下方 */
export const useCompact = () => useMedia('(max-width: 899px)');

/** 内容的自然高度，内容变了跟着变。用来给高度加弹簧 */
export function useHeight(ref: RefObject<HTMLElement | null>, deps: unknown[] = []) {
  const [h, setH] = useState(0);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    setH(el.offsetHeight);
    const ro = new ResizeObserver(() => setH(el.offsetHeight));
    ro.observe(el);
    return () => ro.disconnect();
    // eslint 的依赖检查管不到这里：deps 由调用方给
  }, [ref, ...deps]);
  return h;
}
