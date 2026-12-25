import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { t } from './i18n';
import { mockApi } from './mock';
import type { AppError, ApplyRequest, ApplyResult, ClassicUpdate, CustomSpec, ExplorerStatus, ProgramInfo, RestoreResult, ScanResult, Snapshot, State } from './types';

/** 是否运行在 Tauri 里。浏览器里开发界面时自动换成模拟数据。 */
export const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    if (typeof e === 'object' && e && 'code' in e) throw e as AppError;
    throw { code: 'other', message: String(e) } satisfies AppError;
  }
}

const tauriApi = {
  scan: () => call<ScanResult>('scan'),
  /** 上次的扫描结果，没有时为 null。打开时先显示它，后台再重新扫描 */
  cachedScan: () => call<ScanResult | null>('cached_scan'),
  history: () => call<Snapshot[]>('history'),
  apply: (req: ApplyRequest) => call<ApplyResult>('apply', { req }),
  // force：在 Tidyclick 之外被改过也照样撤销（用户确认过）
  undoChange: (snapshotId: string, changeId: string, force = false) => call<State>('undo_change', { snapshotId, changeId, restartExplorer: false, force }),
  restoreBefore: (snapshotId: string, force = false) => call<RestoreResult>('restore_before', { snapshotId, restartExplorer: false, force }),
  undoRestore: (snapshotId: string, force = false) => call<State>('undo_restore', { snapshotId, restartExplorer: false, force }),
  restartExplorer: () => call<void>('restart_explorer'),
  explorerStatus: () => call<ExplorerStatus>('explorer_status'),
  relaunchElevated: () => call<void>('relaunch_elevated'),
  addCustom: (spec: CustomSpec) => call<ApplyResult>('add_custom', { spec }),
  removeCustom: (itemId: string) => call<ApplyResult>('remove_custom', { itemId }),
  openInRegedit: (path: string) => call<void>('open_in_regedit', { path }),
  revealPath: (path: string) => call<void>('reveal_path', { path }),
  /** 用户取消时为 null */
  pickProgram: () => call<string | null>('pick_program', { text: { title: t('选择程序'), filter: t('程序'), all: t('所有文件') } }),
  programInfo: (path: string) => call<ProgramInfo>('program_info', { path }),
  /** 只能打开本项目在 GitHub 上的页面，和 MENU_SETTINGS */
  openUrl: (url: string) => call<void>('open_url', { url }),
  /** Windows 生成好经典菜单时 */
  onClassic: (f: (u: ClassicUpdate) => void): void => {
    void listen<ClassicUpdate>('classic', ({ payload }) => f(payload));
  },
};

/** Windows 设置里自己的右键菜单页面，有新版菜单的电脑才有 */
export const MENU_SETTINGS = 'ms-settings:personalization-contextmenu';

export const api: typeof tauriApi = inTauri ? tauriApi : mockApi;
