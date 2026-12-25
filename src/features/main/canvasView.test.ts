import { describe, expect, it } from 'vitest';
import { boardAt, clampPan, fitView, MAX_ZOOM, MIN_ZOOM, READABLE, settles, wheelPixels, zoomAt } from './canvasView';

const stage = { w: 340, h: 600 };

describe('preview canvas view', () => {
  it('keeps a menu that fits at 100%, centred at the top', () => {
    expect(fitView(stage, { w: 300, h: 420 })).toEqual({ x: 20, y: 0, s: 1, k: 1 });
  });

  it('only uses the room the insets leave', () => {
    const v = fitView(stage, { w: 300, h: 500 }, { top: 50, bottom: 300 });
    expect(v.s).toBeCloseTo(0.5);
    expect(v.y).toBe(50);
    expect(v.x).toBe(20);
  });

  it('stays readable and brings the selected row into view when the room is small', () => {
    const inset = { top: 50, bottom: 300 };
    const at = (y: number) => fitView(stage, { w: 300, h: 500 }, inset, y);
    expect(at(10)).toMatchObject({ s: READABLE, y: 50 });
    const mid = at(250);
    // The row sits in the middle of the free space
    expect(mid.y + 250 * mid.s).toBeCloseTo(50 + (stage.h - 350) / 2);
    const end = at(490);
    expect(end.y + 500 * end.s).toBeCloseTo(stage.h - 300);
  });

  it('shrinks a long menu until all of it fits, without moving its corner', () => {
    const v = fitView(stage, { w: 336, h: 1200 });
    expect(v.s).toBeCloseTo(0.5);
    expect(v.y).toBeCloseTo(0);
    expect(v.x).toBe(2);
  });

  it('keeps the icon and the corner of the menu in one place, however long the menu is', () => {
    const corner = { x: 90, y: 20 };
    const inset = { top: 50, bottom: 48 };
    const at = (h: number, w = 440) => {
      const v = fitView({ w, h: 700 }, { w: 374, h }, inset, undefined, corner);
      const board = boardAt(v, corner);
      return { s: v.s, menu: [v.x + corner.x * v.s, v.y + corner.y * v.s].map(Math.round), icon: [board.x, board.y, v.k].map(Math.round), bottom: v.y + h * v.s };
    };
    const short = at(300);
    expect(short).toMatchObject({ s: 1, menu: [33 + 90, 70], icon: [33, 50, 1] });
    for (const long of [at(700), at(900), at(1400)]) {
      expect(long.s).toBeLessThan(1);
      expect(long.bottom).toBeCloseTo(700 - 48);
      expect(long).toMatchObject({ menu: short.menu, icon: short.icon });
    }
    // 预览栏拖窄了：菜单缩小，右边不出界，图标还是原来的大小
    const slim = at(300, 330);
    expect(slim).toMatchObject({ menu: [90, 70], icon: [0, 50, 1] });
    expect(90 + 284 * slim.s).toBeCloseTo(330);
  });

  it('zooms the icon along with the menu when the user zooms', () => {
    const corner = { x: 90, y: 20 };
    const from = { x: 30, y: 40, s: 0.8, k: 1 };
    const to = zoomAt(from, 1.6, 200, 300);
    const [a, b] = [boardAt(from, corner), boardAt(to, corner)];
    expect(to.k).toBeCloseTo(2);
    expect(b.x).toBeCloseTo(200 - (200 - a.x) * 2);
    expect(b.y).toBeCloseTo(300 - (300 - a.y) * 2);
  });

  it('starts from the top when even the smallest zoom is not enough', () => {
    const v = fitView(stage, { w: 336, h: 4000 });
    expect(v.s).toBe(MIN_ZOOM);
    expect(v.y).toBe(0);
  });

  it('zooms around the pointer, leaving the point under it in place', () => {
    const v = zoomAt({ x: 20, y: 30, s: 1, k: 1 }, 2, 120, 230);
    // 指针下原来是内容里的 (100, 200)，缩放后还在指针下
    expect((120 - v.x) / v.s).toBeCloseTo(100);
    expect((230 - v.y) / v.s).toBeCloseTo(200);
    expect(zoomAt(v, 99, 0, 0).s).toBe(MAX_ZOOM);
  });

  it('never lets the menu be dragged out of sight', () => {
    const content = { w: 336, h: 420 };
    expect(clampPan({ x: 5000, y: -5000, s: 1, k: 1 }, stage, content)).toEqual({ x: 340 - 48, y: 48 - 420, s: 1, k: 1 });
    expect(clampPan({ x: 10, y: 10, s: 1, k: 1 }, stage, content)).toEqual({ x: 10, y: 10, s: 1, k: 1 });
  });

  it('turns wheel lines and pages into pixels', () => {
    expect(wheelPixels(3, 1, 600)).toBe(48);
    expect(wheelPixels(1, 2, 600)).toBe(600);
    expect(wheelPixels(40, 0, 600)).toBe(40);
  });
});

describe('settles', () => {
  const now = { x: 10, y: 50, s: 0.85, k: 1 };
  it('leaves the menu alone when it only got a row shorter', () => {
    expect(settles(now, { x: 9, y: 62, s: 0.88, k: 1 })).toBe(true);
  });
  it('moves when it no longer fits, or fits much better', () => {
    expect(settles(now, { ...now, s: 0.82 })).toBe(false);
    expect(settles(now, { ...now, s: 1 })).toBe(false);
    expect(settles(now, { ...now, y: -20 })).toBe(false);
  });
});
