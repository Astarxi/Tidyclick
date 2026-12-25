import { useEffect, useSyncExternalStore } from 'react';

/**
 * 有的软件图标是一整片白色或黑色的线条（给深色或浅色任务栏用的），放在同色的界面上就看不见。
 * light：几乎全白；dark：几乎全黑；normal：看得清，不用管。
 */
export type IconTone = 'light' | 'dark' | 'normal';

/** 像素：RGBA，每个分量 0–255。只看不透明的部分，有一点颜色就算 normal。深灰（ChatGPT 的线条）在深色界面上也看不清，算黑的 */
export function toneOf(px: ArrayLike<number>): IconTone {
  let n = 0;
  let light = 0;
  let dark = 0;
  for (let i = 0; i < px.length; i += 4) {
    if (px[i + 3] < 128) continue;
    n++;
    const [r, g, b] = [px[i], px[i + 1], px[i + 2]];
    if (Math.min(r, g, b) > 205) light++;
    else if (Math.max(r, g, b) < 105) dark++;
  }
  if (!n) return 'normal';
  return light / n > 0.92 ? 'light' : dark / n > 0.92 ? 'dark' : 'normal';
}

const SIDE = 24;
const tones = new Map<string, IconTone>();
const waiting = new Set<string>();
const listeners = new Set<() => void>();

function measure(url: string) {
  if (tones.has(url) || waiting.has(url)) return;
  waiting.add(url);
  const img = new Image();
  const done = (tone: IconTone) => {
    waiting.delete(url);
    tones.set(url, tone);
    if (tone !== 'normal') listeners.forEach((f) => f());
  };
  img.onerror = () => done('normal');
  img.onload = () => {
    const c = document.createElement('canvas');
    c.width = c.height = SIDE;
    const ctx = c.getContext('2d', { willReadFrequently: true });
    if (!ctx) return done('normal');
    ctx.drawImage(img, 0, 0, SIDE, SIDE);
    done(toneOf(ctx.getImageData(0, 0, SIDE, SIDE).data));
  };
  img.src = url;
}

const subscribe = (f: () => void) => {
  listeners.add(f);
  return () => void listeners.delete(f);
};

export function useIconTone(url: string): IconTone {
  useEffect(() => measure(url), [url]);
  return useSyncExternalStore(subscribe, () => tones.get(url) ?? 'normal');
}
