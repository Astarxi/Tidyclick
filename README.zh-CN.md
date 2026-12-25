<p align="center">
  <img src="assets/icon.svg" width="88" height="88" alt="Tidyclick 图标">
</p>

<h1 align="center">Tidyclick</h1>

<p align="center">
  一个现代的 <b>Windows 右键菜单管理器</b>，同时管理 Windows 11 新菜单和经典右键菜单。<br>
  改动时实时预览，每一项都标出来自哪个软件，任何改动一键撤销。
</p>

<p align="center">
  <a href="README.md">English</a> · 简体中文
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshot-dark.zh-CN.png">
    <img src="docs/screenshot-light.zh-CN.png" alt="Tidyclick 主界面：按来源软件分组的右键菜单项，右侧是 Windows 11 右键菜单的实时预览">
  </picture>
</p>

<p align="center">
  <img src="docs/demo.gif" width="720" alt="在列表里关掉一项，直接在预览菜单里点掉另一项，应用，再在快照里撤销其中一项">
</p>

## 为什么做它

每装一个软件，右键菜单就多几行。Windows 11 又把右键菜单拆成了两层：新的精简菜单，和藏在“显示更多选项”后面的经典菜单。2026 年 11 月的更新又换了一次：软件加的项收进“应用扩展”，经典菜单要按住 <kbd>Shift</kbd> 右键才有。Tidyclick 把它们放在一起管。

- **实时预览**：列表旁边就是一份右键菜单的还原，拨动开关时立刻看到效果，也可以直接在菜单上点掉某一项。应用之前什么都不会写入。
- **按来源软件分组**：每一项都显示来源软件、发布者和图标，关掉之前心里有数。
- **看得出谁拖慢了右键**：在你的电脑上实测每个扩展让菜单多等多久，慢的在那一行写明。软件卸载后留下的空壳也会标出来。
- **关掉的又冒出来看得到**：软件更新或系统升级把你关掉的项又打开了，那一行会写明什么时候关过。
- **Win11 新菜单和经典菜单一起管**：打包应用的新菜单项、经典命令和 Shell 扩展、“新建”和“发送到”子菜单，以及特定文件类型的菜单，都在同一个列表里，每项标明在哪一层。
- **别的工具关掉的项也在**：被 ContextMenuManager 等工具隐藏的项同样列出来，可以重新打开。
- **添加自己的菜单项**：给文件、图片、文件夹、桌面或驱动器加一个“用 … 打开”，不要了一键删掉。
- **任何改动都能撤销**：每次应用都存成快照。可以撤销单项，也可以还原到任意时间点，还原本身也能撤销。
- **不删除任何东西**：只使用 Windows 自带的开关，写入的每个值都记下原值。
- **键盘友好**：<kbd>Ctrl</kbd>+<kbd>K</kbd> 搜索菜单项、软件、文件类型和操作，<kbd>Ctrl</kbd>+<kbd>F</kbd> 筛选当前列表，方向键和空格逐项开关，<kbd>Ctrl</kbd>+<kbd>Z</kbd> 撤回，<kbd>Ctrl</kbd>+<kbd>Enter</kbd> 应用，<kbd>Ctrl</kbd>+<kbd>H</kbd> 打开快照。
- **一键切回经典菜单**：让 Windows 11 右键直接显示完整的经典菜单，随时可以切回来。微软从 2026 年 11 月起陆续换上的新版菜单也管得住，网上常见的注册表改法在它上面已经不起作用。
- **中文和英文界面**：跟随 Windows 显示语言，也可以在设置里选。

## 原理

| 菜单项类型 | Tidyclick 怎么关闭它 | 是否需要管理员权限 |
| --- | --- | --- |
| 经典命令（`shell\<verb>`） | 在 `HKEY_CURRENT_USER` 下命令的同一位置加一个空的 `LegacyDisable` 值。注册给所有用户的命令，这个键里只有这一个值，所以只对你隐藏 | 不需要 |
| 经典 Shell 扩展（`shellex\ContextMenuHandlers`） | 把处理程序的 CLSID 加进当前用户的 `Shell Extensions\Blocked` | 不需要 |
| Win11 打包应用菜单（MSIX 里的 `IExplorerCommand`） | 同样加进屏蔽列表 | 不需要 |
| “新建”子菜单（`ShellNew`） | 把该文件类型的 `ShellNew` 键改名为 `-ShellNew` | 只有注册给所有用户的文件类型需要 |
| “发送到”子菜单 | 隐藏你 `SendTo` 文件夹里的快捷方式 | 不需要 |
| Win11 默认显示经典菜单 | 创建 `HKCU\Software\Classes\CLSID\{86ca1aa0-…}\InprocServer32`，以及 2026 年 11 月新版菜单对应的 `{51668040-…}`，默认值都为空 | 不需要 |

重新开启时只撤掉当初加上的东西。历史记录保存在 `%APPDATA%\io.github.astarxi.tidyclick\history.json`，首次扫描时的状态会作为基线保留，随时可以在“快照”里回到它。

如果用另一个账户的管理员密码提权打开 Tidyclick，改的仍然是当前登录的人的菜单，而不是管理员账户的。

## 下载

在 [Releases](../../releases) 下载最新版本：

- `Tidyclick_<版本>_x64-setup.exe` 为当前用户安装，不需要管理员权限。
- `Tidyclick_<版本>_x64-portable.exe` 免安装直接运行。
- `SHA256SUMS.txt` 里是校验值。

支持 Windows 11 和 Windows 10（x64）。Windows 10 需要 [WebView2 运行库](https://developer.microsoft.com/microsoft-edge/webview2/)，装了 Edge 的电脑一般已经有了。

**“Windows 已保护你的电脑”**：程序还没有代码签名，第一次打开时 SmartScreen 可能会拦下。点“更多信息”，再点“仍要运行”。可以先核对文件的校验值和 `SHA256SUMS.txt` 是否一致：`Get-FileHash .\Tidyclick_<版本>_x64-setup.exe`。

**卸载**：卸载程序会问要不要把右键菜单恢复成第一次用 Tidyclick 之前的样子（有不同时才问）。免安装版请在删除前自己操作：“快照” → “回到最初状态”。

**隐私**：Tidyclick 不会把你或电脑的任何信息发到任何地方。唯一的联网是可选的新版本检查：最多每天一次向 `api.github.com` 查询本仓库的最新发布，可以在设置里关掉。

如果 Tidyclick 意外关闭，原因会记在 `%LOCALAPPDATA%\io.github.astarxi.tidyclick\logs\crash.log`。

## 从源码构建

需要：Windows 10/11、[Node.js](https://nodejs.org) 22+、[Rust](https://rustup.rs) stable，以及 [Tauri 的前置依赖](https://tauri.app/start/prerequisites/)（Microsoft C++ 生成工具和 WebView2，Windows 11 已自带 WebView2）。

```powershell
npm install
npm run tauri dev      # 运行应用
npm run tauri build    # 生成安装包，在 target\release\bundle\nsis
```

只改界面？`npm run dev` 会在任意系统的浏览器里打开 http://localhost:5173，使用示例数据。

## 发布新版本

1. 改 `src-tauri/tauri.conf.json`、`package.json` 和根目录 `Cargo.toml` 里的版本号。
2. 提交后打标签并推送：`git tag v0.2.0 && git push origin v0.2.0`。
3. Release 工作流会生成两个文件和 `SHA256SUMS.txt`，并建好一个草稿发布。在 GitHub 上检查后点发布。

引擎的测试用内存注册表，在任何系统上都能跑：

```sh
cargo test -p tidyclick-core
```

## 参与贡献

欢迎提 issue 和 PR，见 [CONTRIBUTING.md](CONTRIBUTING.md)。安全问题请按 [SECURITY.md](SECURITY.md) 私下报告。更新记录见 [CHANGELOG.md](CHANGELOG.md)。

## 许可证

[MIT](LICENSE)。界面里打包了 Inter 字体和思源黑体（Noto Sans SC）的子集，两者都采用 [SIL 开放字体许可证 1.1](src/assets/fonts/OFL.txt)。
