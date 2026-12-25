// 检查新版本：打开时问一下 GitHub 最新发布的版本号，比当前新就提示，给出下载页。
// 只发这一个请求，不带任何个人信息；可以在设置里关掉。一天最多查一次。

export const RELEASES_API = 'https://api.github.com/repos/Astarxi/Tidyclick/releases/latest';
export const RELEASES_PAGE = 'https://github.com/Astarxi/Tidyclick/releases';
const DAY = 86_400_000;

export interface Release {
  version: string;
  url: string;
}

/** 把 v1.2.3、1.2.3-beta.1 这类版本号拆成数字；拆不出来时返回 null */
function parse(v: string): number[] | null {
  const m = /^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?$/.exec(v.trim());
  if (!m) return null;
  // 预发布版排在正式版前面：1.2.3-beta < 1.2.3
  return [+m[1], +m[2], +m[3], m[4] ? 0 : 1];
}

export function isNewer(latest: string, current: string) {
  const a = parse(latest);
  const b = parse(current);
  if (!a || !b) return false;
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return a[i] > b[i];
  return false;
}

/** 上次查过还不到一天就跳过 */
export function due(lastCheck: number | null, now = Date.now()) {
  return lastCheck === null || now - lastCheck >= DAY || now < lastCheck;
}

/** 查最新发布；没有新版本、仓库还没公开、断网时都返回 null */
export async function fetchLatest(current: string, fetcher: typeof fetch = fetch): Promise<Release | null> {
  try {
    const ctl = new AbortController();
    const t = setTimeout(() => ctl.abort(), 8000);
    const res = await fetcher(RELEASES_API, { headers: { Accept: 'application/vnd.github+json' }, signal: ctl.signal });
    clearTimeout(t);
    if (!res.ok) return null;
    const data = (await res.json()) as { tag_name?: string; html_url?: string; draft?: boolean; prerelease?: boolean };
    if (!data.tag_name || data.draft || data.prerelease) return null;
    if (!isNewer(data.tag_name, current)) return null;
    // 只接受本项目发布页的地址
    const url = typeof data.html_url === 'string' && data.html_url.startsWith(`${RELEASES_PAGE}/`) ? data.html_url : RELEASES_PAGE;
    return { version: data.tag_name.replace(/^v/, ''), url };
  } catch {
    return null;
  }
}
