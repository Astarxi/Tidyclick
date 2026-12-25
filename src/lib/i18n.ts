// 界面语言。源码里的文字就是中文原文，t() 按当前语言换成英文；没有译文时原样显示。
// 换语言时整页重新加载（见 setLangPref），所以模块顶层的 t() 也能拿到新语言。
import { EN, EN_PATTERNS } from './locales/en';

export type Lang = 'zh' | 'en';
export type LangPref = 'system' | Lang;

const KEY = 'tidyclick.lang';

function readPref(): LangPref {
  try {
    const v = localStorage.getItem(KEY);
    return v === 'zh' || v === 'en' ? v : 'system';
  } catch {
    return 'system';
  }
}

/** 系统语言：WebView2 跟着 Windows 的显示语言 */
export function systemLang(): Lang {
  if (import.meta.env.MODE === 'test') return 'zh';
  const langs = typeof navigator === 'undefined' ? [] : [...(navigator.languages ?? []), navigator.language];
  const first = langs.find(Boolean) ?? 'zh-CN';
  return /^zh\b/i.test(first) ? 'zh' : 'en';
}

let pref: LangPref = readPref();
let lang: Lang = pref === 'system' ? systemLang() : pref;

export const getLang = () => lang;
export const getLangPref = () => pref;

/** 换语言：记下来，由调用方重新加载页面 */
export function saveLangPref(p: LangPref) {
  try {
    if (p === 'system') localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, p);
  } catch {
    // 存不了就只在这次生效
  }
  pref = p;
}

/** 测试用 */
export function setLangForTest(l: Lang) {
  lang = l;
}

type Vars = Record<string, string | number>;

function fill(s: string, vars?: Vars) {
  if (!vars) return s;
  return s.replace(/\{(\w+)\}/g, (m, k: string) => {
    // {s}：英文复数，n 为 1 时为空
    if (k === 's' && !('s' in vars)) return Number(vars.n) === 1 ? '' : 's';
    return k in vars ? String(vars[k]) : m;
  });
}

/**
 * 翻译界面上的一句话。text 是中文原文，可以带 {name} 占位符。
 * 同一个词在不同地方译法不同时，在后面加 #场景 区分，比如 '关闭#window'，中文显示时去掉。
 */
export function t(text: string, vars?: Vars): string {
  const hash = text.indexOf('#');
  const zh = hash > 0 ? text.slice(0, hash) : text;
  if (lang === 'zh') return fill(zh, vars);
  const en = EN[text] ?? EN[zh];
  return fill(en ?? zh, vars);
}

/**
 * 翻译后端（Rust）给的文字：快照标题、改动说明、出错提示。
 * 先查整句，再按句式（比如“关闭「X」”）换，最后按“ · ”拆开逐段换。
 */
export function tr(text: string | null | undefined): string {
  if (!text) return text ?? '';
  if (lang === 'zh') return text;
  const exact = EN[text];
  if (exact !== undefined) return exact;
  for (const [re, to] of EN_PATTERNS) {
    const m = re.exec(text);
    if (m) return to(m, tr);
  }
  if (text.includes(' · ')) return text.split(' · ').map(tr).join(' · ');
  if (text.includes('、')) {
    const parts = text.split('、');
    if (parts.every((p) => EN[p] !== undefined)) return parts.map((p) => EN[p]).join(', ');
  }
  return text;
}
