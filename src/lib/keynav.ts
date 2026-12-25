const root = document.documentElement;
const WALK = new Set(['Tab', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight']);

/** 正在用键盘走动，不是用鼠标点的 */
export const byKeys = () => root.dataset.nav === 'keys';

/** 按 Tab、方向键走动时在 <html> 上记下 data-nav="keys"，鼠标一点就去掉；焦点框和键盘提示只看它 */
export function watchKeyNav() {
  window.addEventListener(
    'keydown',
    (e) => {
      if (WALK.has(e.key) && !e.ctrlKey && !e.altKey && !e.metaKey) root.dataset.nav = 'keys';
    },
    true,
  );
  window.addEventListener('pointerdown', () => delete root.dataset.nav, true);
}
