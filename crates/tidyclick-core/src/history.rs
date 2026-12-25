//! 改动历史：每次应用改动存成一张快照，每条改动带着精确的注册表 before / after。

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::ops::Op;

/// 快照保留 30 天（首次扫描的基线一直保留）
pub const RETENTION_MS: u64 = 30 * 24 * 3600 * 1000;

/// 扫描范围的版本。扫描能找到更多种类的菜单项时加一，
/// 升级后第一次扫描多出来的项就不会被当成“软件新加的”。
/// 1：静态命令、Shell 扩展、打包扩展；2：加上新建、发送到、按文件类型的菜单；
/// 3：没加引号、文件又不在了的命令，路径认全了（以前只认出 C:\Program，项的 id 跟着变）
pub const COVERAGE: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeAction {
    Disable,
    Enable,
    /// 检测到软件新加了菜单项
    Added,
    ClassicOn,
    ClassicOff,
    Baseline,
    /// 上次写到一半退出，没能自动退回的那部分
    Recovered,
    /// 在 Tidyclick 里添加了菜单项
    Created,
    /// 删除了在 Tidyclick 里添加的菜单项
    Removed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SnapshotKind {
    Baseline,
    Manual,
    Detected,
    Restore,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeRecord {
    pub id: String,
    pub action: ChangeAction,
    pub item_id: Option<String>,
    pub name: String,
    pub detail: String,
    pub undone: bool,
    /// 这条改动实际写过的注册表操作
    #[serde(default)]
    pub ops: Vec<Op>,
    /// 改动后要重启资源管理器才生效
    #[serde(default)]
    pub restart: bool,
    /// 还原快照里的一条：它撤销的是哪一条（快照 id，改动 id）
    #[serde(default)]
    pub reverts: Option<(String, String)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub id: String,
    pub time: u64,
    pub title: String,
    pub kind: SnapshotKind,
    pub changes: Vec<ChangeRecord>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Baseline {
    pub time: u64,
    pub states: BTreeMap<String, bool>,
    pub classic: bool,
}

/// 正在写进注册表的一批改动。写之前先存盘，写完和新的历史一起清掉；
/// 下次启动时它还在，就说明上次写到一半退出了。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Journal {
    pub time: u64,
    pub title: String,
    pub ops: Vec<Op>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryData {
    pub version: u32,
    /// 新的在前
    pub snapshots: Vec<Snapshot>,
    /// 见过的菜单项，用来发现软件新加的项
    pub known: BTreeSet<String>,
    pub baseline: Option<Baseline>,
    #[serde(default)]
    pub journal: Option<Journal>,
    /// 上次扫描用的扫描范围（见 COVERAGE）。老版本的历史文件里没有，读出来是 0
    #[serde(default)]
    pub coverage: u32,
}

impl Default for HistoryData {
    fn default() -> Self {
        Self { version: 1, snapshots: Vec::new(), known: BTreeSet::new(), baseline: None, journal: None, coverage: 0 }
    }
}

pub struct HistoryStore {
    path: Option<PathBuf>,
    pub data: HistoryData,
}

impl HistoryStore {
    pub fn in_memory() -> Self {
        Self { path: None, data: HistoryData::default() }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// 读不出来（比如文件损坏）时把旧文件改名留底，从空历史开始，不让应用打不开
    pub fn load(path: &Path) -> Self {
        let data = match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice::<HistoryData>(&bytes) {
                Ok(d) => d,
                Err(_) => {
                    let _ = std::fs::rename(path, path.with_extension(format!("broken-{}.json", now_ms())));
                    HistoryData::default()
                }
            },
            Err(_) => HistoryData::default(),
        };
        Self { path: Some(path.to_path_buf()), data }
    }

    /// 先写临时文件、确认落盘，再改名替换，断电也不会留下半个文件
    pub fn save(&self) -> Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(&self.data).map_err(|e| crate::Error::Io(e.to_string()))?;
        {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn prune(&mut self, now: u64) {
        self.data.snapshots.retain(|s| s.kind == SnapshotKind::Baseline || now.saturating_sub(s.time) <= RETENTION_MS);
    }

    pub fn find(&self, snap_id: &str) -> Option<usize> {
        self.data.snapshots.iter().position(|s| s.id == snap_id)
    }

    pub fn change_mut(&mut self, snap_id: &str, change_id: &str) -> Option<&mut ChangeRecord> {
        self.data.snapshots.iter_mut().find(|s| s.id == snap_id)?.changes.iter_mut().find(|c| c.id == change_id)
    }

    pub fn views(&self) -> Vec<SnapshotView> {
        self.data.snapshots.iter().map(SnapshotView::from).collect()
    }
}

// ------------------------------------------------------------------------------------------
// 给前端看的版本：不带注册表细节
// ------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeView {
    pub id: String,
    pub action: ChangeAction,
    pub item_id: Option<String>,
    pub name: String,
    pub detail: String,
    pub undone: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotView {
    pub id: String,
    pub time: u64,
    pub title: String,
    pub kind: SnapshotKind,
    pub changes: Vec<ChangeView>,
}

impl From<&Snapshot> for SnapshotView {
    fn from(s: &Snapshot) -> Self {
        SnapshotView {
            id: s.id.clone(),
            time: s.time,
            title: s.title.clone(),
            kind: s.kind,
            changes: s
                .changes
                .iter()
                .map(|c| ChangeView {
                    id: c.id.clone(),
                    action: c.action,
                    item_id: c.item_id.clone(),
                    name: c.name.clone(),
                    detail: c.detail.clone(),
                    undone: c.undone,
                })
                .collect(),
        }
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// 时间 + 计数器，够用且不需要随机数
pub fn new_id(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}{}{}", radix36(now_ms()), radix36(n as u64))
}

fn radix36(mut n: u64) -> String {
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".into();
    }
    let mut s = Vec::new();
    while n > 0 {
        s.push(D[(n % 36) as usize]);
        n /= 36;
    }
    s.reverse();
    String::from_utf8(s).unwrap()
}
