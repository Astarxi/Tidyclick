/** 预览画布的视图：先平移 (x, y)，再按 s 缩放，原点在左上角 */
export interface View {
  x: number;
  y: number;
  s: number;
  /** 底板（点阵、被右键的图标）的缩放。菜单太长要缩小时底板不缩，始终是 1；用户自己缩放时两者一起变 */
  k: number;
}

/** 菜单左上角在内容里的位置。它左边是被右键的图标 */
export interface Corner {
  x: number;
  y: number;
}

export interface Size {
  w: number;
  h: number;
}

export const MIN_ZOOM = 0.25;
export const MAX_ZOOM = 3;
/** 点一下放大、缩小按钮或按 +/- 键时的倍数 */
export const ZOOM_STEP = 1.25;

export const clampZoom = (s: number) => Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, s));

/** 画布四周被别的东西挡住的地方：上面的切换按钮、下面的缩放按钮或详情卡片 */
export interface Inset {
  top: number;
  bottom: number;
}

/** 有选中项时最多缩到这么小：再小字就看不清了，宁可只露出菜单的一段 */
export const READABLE = 0.85;

/**
 * 让整张菜单放得下：放得下就按 100% 摆在上方居中，放不下就缩小到刚好放下；
 * 缩到最小还放不下时从顶上开始看。inset 里的地方不用来放菜单。
 * 不管缩多少，菜单的左上角都在同一个地方，旁边的图标也就不动：换个位置看，菜单长短不同、缩放不同，图标不会跟着跳。
 * 给了 focusY（选中的那一行在内容里的位置）时，不缩到看不清，而是把那一行挪到中间。
 */
export function fitView(stage: Size, content: Size, inset: Inset = { top: 0, bottom: 0 }, focusY?: number, corner: Corner = { x: 0, y: 0 }): View {
  const room = stage.h - inset.top - inset.bottom - corner.y;
  const menu = { w: content.w - corner.x, h: content.h - corner.y };
  if (menu.w <= 0 || menu.h <= 0 || stage.w <= corner.x || room <= 0) return { x: 0, y: inset.top, s: 1, k: 1 };
  const wide = Math.min(1, (stage.w - corner.x) / menu.w);
  const whole = Math.min(wide, room / menu.h);
  const s = clampZoom(focusY === undefined ? whole : Math.max(whole, Math.min(wide, READABLE)));
  const x = Math.max(0, (stage.w - content.w) / 2) + corner.x * (1 - s);
  const y = inset.top + corner.y * (1 - s);
  const spare = room - menu.h * s;
  if (focusY === undefined || spare >= 0) return { s, x, y, k: 1 };
  return { s, x, y: y + Math.min(0, Math.max(spare, room / 2 - (focusY - corner.y) * s)), k: 1 };
}

/** 底板的位置：和菜单的左上角连在一起 */
export const boardAt = (v: View, corner: Corner) => ({ x: v.x + corner.x * (v.s - v.k), y: v.y + corner.y * (v.s - v.k) });

/** 现在的视图和该在的位置差得不多：不用动。放不下了（要再缩小）就一定要动 */
export function settles(now: View, next: View): boolean {
  return next.s > now.s - 0.001 && next.s < now.s * 1.08 && Math.abs(next.y - now.y) < 40;
}

/** 以画布上的一点 (px, py) 为中心缩放到 s：那一点下面的内容不动 */
export function zoomAt(v: View, s: number, px: number, py: number): View {
  const next = clampZoom(s);
  const k = next / v.s;
  return { s: next, x: px - (px - v.x) * k, y: py - (py - v.y) * k, k: v.k * k };
}

/** 别把整张菜单拖出视野：四边都至少留 margin 在画布里 */
export function clampPan(v: View, stage: Size, content: Size, margin = 48): View {
  const w = content.w * v.s;
  const h = content.h * v.s;
  const mx = Math.min(margin, w);
  const my = Math.min(margin, h);
  return {
    ...v,
    x: Math.min(stage.w - mx, Math.max(mx - w, v.x)),
    y: Math.min(stage.h - my, Math.max(my - h, v.y)),
  };
}

/** 滚轮的一格换算成像素：有的鼠标按行、按页报 */
export function wheelPixels(delta: number, mode: number, pageHeight: number) {
  return mode === 1 ? delta * 16 : mode === 2 ? delta * pageHeight : delta;
}
