//! Win11 的贴靠布局：鼠标停在最大化按钮上时弹出分屏布局。
//!
//! 系统只在窗口对“这一点是什么”（WM_NCHITTEST）回答“最大化按钮”时才弹。我们的标题栏是网页画的，
//! 整个窗口内容又被 WebView2 的子窗口盖住，主窗口根本收不到这个询问。所以在网页的最大化按钮上面
//! 放一个透明的原生子窗口，由它回答 HTMAXBUTTON。它从不绘制，看到的仍是网页上的按钮；
//! 鼠标进出、按下、点击由它转告网页，网页据此显示悬停效果并切换最大化。

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::OnceLock;

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, LoadCursorW, RegisterClassExW, SetCursor, SetWindowPos, HTMAXBUTTON, HWND_TOP, IDC_ARROW, SWP_HIDEWINDOW,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, WINDOW_EX_STYLE, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE,
    WM_NCMOUSEMOVE, WM_SETCURSOR, WNDCLASSEXW, WS_CHILD, WS_CLIPSIBLINGS,
};

/// 告诉网页的事
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapEvent {
    /// 鼠标进来了 / 出去了
    Hover(bool),
    /// 按下 / 松开
    Press(bool),
    /// 在按钮上按下又松开：切换最大化
    Click,
}

type Callback = Box<dyn Fn(SnapEvent) + Send + Sync>;

static CALLBACK: OnceLock<Callback> = OnceLock::new();
/// 那个透明子窗口。HWND 不能直接放进 static，存成整数
static OVERLAY: AtomicIsize = AtomicIsize::new(0);
static HOVER: AtomicBool = AtomicBool::new(false);
static PRESSED: AtomicBool = AtomicBool::new(false);

fn emit(e: SnapEvent) {
    if let Some(f) = CALLBACK.get() {
        f(e);
    }
}

fn overlay() -> Option<HWND> {
    match OVERLAY.load(Ordering::Acquire) {
        0 => None,
        h => Some(HWND(h as *mut core::ffi::c_void)),
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTMAXBUTTON as isize),
        WM_NCMOUSEMOVE => {
            if !HOVER.swap(true, Ordering::AcqRel) {
                // 要知道鼠标什么时候离开
                let mut t = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut t);
                emit(SnapEvent::Hover(true));
            }
            // 贴靠布局是系统在默认处理里弹出的，必须交给它
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_NCMOUSELEAVE => {
            HOVER.store(false, Ordering::Release);
            if PRESSED.swap(false, Ordering::AcqRel) {
                emit(SnapEvent::Press(false));
            }
            emit(SnapEvent::Hover(false));
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        // 按下、松开自己处理。交给默认处理的话，它会去最大化这个子窗口本身
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
            PRESSED.store(true, Ordering::Release);
            emit(SnapEvent::Press(true));
            LRESULT(0)
        }
        WM_NCLBUTTONUP => {
            if PRESSED.swap(false, Ordering::AcqRel) {
                emit(SnapEvent::Press(false));
                emit(SnapEvent::Click);
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if let Ok(c) = LoadCursorW(None, IDC_ARROW) {
                SetCursor(Some(c));
            }
            LRESULT(1)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// 在主窗口上建好透明子窗口（先不显示）。要在主窗口所在的线程里调用，消息才会送到这里。
/// `parent` 是主窗口的 HWND。
pub fn attach(parent: isize, on_event: impl Fn(SnapEvent) + Send + Sync + 'static) -> crate::Result<()> {
    if overlay().is_some() {
        return Ok(());
    }
    let _ = CALLBACK.set(Box::new(on_event));
    unsafe {
        let module = GetModuleHandleW(None).map_err(|e| crate::Error::Unsupported(e.message()))?;
        let class = w!("TidyclickSnapOverlay");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: module.into(),
            lpszClassName: class,
            // 不画背景：看到的仍是下面网页上的按钮
            ..Default::default()
        };
        RegisterClassExW(&wc);
        // 不加任何扩展样式：WS_EX_LAYERED、WS_EX_TRANSPARENT 都会让它收不到命中测试
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!(""),
            WS_CHILD | WS_CLIPSIBLINGS,
            0,
            0,
            0,
            0,
            Some(HWND(parent as *mut core::ffi::c_void)),
            None,
            Some(module.into()),
            None,
        )
        .map_err(|e| crate::Error::Unsupported(e.message()))?;
        OVERLAY.store(hwnd.0 as isize, Ordering::Release);
    }
    Ok(())
}

/// 把透明子窗口放到网页最大化按钮的位置（相对主窗口客户区的物理像素）；None 时藏起来。
/// 每次都放到最上层：WebView2 的子窗口可能是后建的，会盖住它。
pub fn place(rect: Option<(i32, i32, i32, i32)>) {
    let Some(hwnd) = overlay() else { return };
    unsafe {
        let _ = match rect {
            Some((x, y, w, h)) if w > 0 && h > 0 => SetWindowPos(hwnd, Some(HWND_TOP), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW),
            _ => {
                HOVER.store(false, Ordering::Release);
                PRESSED.store(false, Ordering::Release);
                SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_HIDEWINDOW)
            }
        };
    }
}
