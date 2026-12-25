// 首帧前定好主题，避免闪一下另一种颜色。放成独立文件，不依赖 CSP 放行内联脚本。
(function () {
  try {
    var pref = localStorage.getItem('tidyclick.theme') || 'system';
    var dark = pref === 'dark' || (pref === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  } catch (e) {
    document.documentElement.dataset.theme = 'dark';
  }
})();
