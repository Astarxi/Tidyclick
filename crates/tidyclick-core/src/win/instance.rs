//! 只允许同时开一个 Tidyclick。两个实例同时改注册表、同时写历史文件会互相覆盖，
//! 所以第二次打开时只把已经开着的窗口叫到前面，自己退出。

use std::sync::Mutex;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

// 名字里沿用 0.2 之前的应用标识：新旧两个版本同时打开时也能认出彼此
fn mutex_name() -> PCWSTR {
    w!("Local\\Tidyclick-io.github.tidyclick")
}

fn event_name() -> PCWSTR {
    w!("Local\\Tidyclick-io.github.tidyclick-show")
}

/// HRESULT_FROM_WIN32(ERROR_ACCESS_DENIED)
const E_ACCESS_DENIED: i32 = 0x8007_0005_u32 as i32;

/// 互斥量句柄。HANDLE 不能直接放进 static，存成整数
static GUARD: Mutex<Option<usize>> = Mutex::new(None);

pub enum Acquire {
    /// 我们是唯一的一个
    First,
    /// 已经有一个在运行
    Running,
    /// 已经有一个以管理员身份在运行，普通权限的我们连通知它都做不到
    RunningElevated,
}

/// 拿“唯一实例”的锁
pub fn acquire() -> Acquire {
    let Ok(mut guard) = GUARD.lock() else { return Acquire::First };
    if guard.is_some() {
        return Acquire::First;
    }
    match unsafe { CreateMutexW(None, false, mutex_name()) } {
        Ok(h) => {
            if unsafe { GetLastError() }.0 == ERROR_ALREADY_EXISTS.0 {
                let _ = unsafe { CloseHandle(h) };
                Acquire::Running
            } else {
                *guard = Some(h.0 as usize);
                Acquire::First
            }
        }
        Err(e) if e.code().0 == E_ACCESS_DENIED => Acquire::RunningElevated,
        // 别的原因建不了锁：不拦着用户，照常打开
        Err(_) => Acquire::First,
    }
}

/// 放开锁。以管理员身份重新打开自己之前要先放开，不然新开的那个会以为已经有一个在运行。
pub fn release() {
    if let Ok(mut guard) = GUARD.lock() {
        if let Some(h) = guard.take() {
            let _ = unsafe { CloseHandle(HANDLE(h as *mut core::ffi::c_void)) };
        }
    }
}

/// 第二个实例调用：请已经开着的那个把窗口显示出来。返回 false 表示没通知到。
pub fn signal_running() -> bool {
    unsafe {
        // 我们是用户刚打开的前台程序，把“切到前台”的权利让给对方
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        match OpenEventW(EVENT_MODIFY_STATE, false, event_name()) {
            Ok(h) => {
                let ok = SetEvent(h).is_ok();
                let _ = CloseHandle(h);
                ok
            }
            Err(_) => false,
        }
    }
}

/// 第一个实例调用：在后台等别的实例来敲门，敲一次调一次 on_show
pub fn listen<F: Fn() + Send + 'static>(on_show: F) {
    let Ok(h) = (unsafe { CreateEventW(None, false, false, event_name()) }) else { return };
    let raw = h.0 as usize;
    let _ = std::thread::Builder::new().name("single-instance".into()).spawn(move || loop {
        let h = HANDLE(raw as *mut core::ffi::c_void);
        if unsafe { WaitForSingleObject(h, INFINITE) }.0 != 0 {
            break;
        }
        on_show();
    });
}
