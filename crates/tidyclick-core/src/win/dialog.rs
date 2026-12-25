//! 系统的“打开”对话框。COM 要求在单线程套间里用，所以放到单独的线程里跑，调用方等它关掉。

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FileOpenDialog, IFileDialog, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, SIGDN_FILESYSPATH};

/// 弹出对话框，返回选中的文件路径；用户取消时返回 None。
/// `owner` 是主窗口的 HWND（存成整数），对话框会挡住它直到关闭。`filters` 是（说明，通配符）。
pub fn pick(owner: Option<isize>, title: &str, filters: &[(&str, &str)]) -> Option<String> {
    let title = title.to_string();
    let filters: Vec<(String, String)> = filters.iter().map(|(n, s)| (n.to_string(), s.to_string())).collect();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let r = show(owner, &title, &filters);
        CoUninitialize();
        r
    })
    .join()
    .ok()
    .flatten()
}

unsafe fn show(owner: Option<isize>, title: &str, filters: &[(String, String)]) -> Option<String> {
    let dialog: IFileDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
    // 字符串要一直活到 SetFileTypes 用完
    let names: Vec<(HSTRING, HSTRING)> = filters.iter().map(|(n, s)| (HSTRING::from(n.as_str()), HSTRING::from(s.as_str()))).collect();
    let specs: Vec<COMDLG_FILTERSPEC> = names.iter().map(|(n, s)| COMDLG_FILTERSPEC { pszName: PCWSTR(n.as_ptr()), pszSpec: PCWSTR(s.as_ptr()) }).collect();
    if !specs.is_empty() {
        dialog.SetFileTypes(&specs).ok()?;
    }
    dialog.SetTitle(&HSTRING::from(title)).ok()?;
    let options = dialog.GetOptions().ok()? | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_FILEMUSTEXIST;
    dialog.SetOptions(options).ok()?;
    // 用户点了取消也会返回错误
    dialog.Show(owner.map(|h| HWND(h as *mut core::ffi::c_void))).ok()?;
    let p = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let path = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as *const _));
    path.filter(|s| !s.is_empty())
}
