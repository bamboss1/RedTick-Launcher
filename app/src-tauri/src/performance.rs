use serde::{Deserialize, Serialize};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Balanced,
    Light,
}

#[derive(Serialize, Debug)]
pub struct Budget {
    pub total: u64,
    pub available: u64,
    pub balanced: Option<u64>,
    pub light: Option<u64>,
}

impl Budget {
    pub fn heap(&self, mode: Mode) -> Option<u64> {
        match mode {
            Mode::Balanced => self.balanced,
            Mode::Light => self.light,
        }
    }
}

// MiB. This limits the Java heap, not the entire game process. Leave headroom
// for native allocations, integrated graphics, Windows and other applications.
fn plan(total: u64, available: u64) -> Budget {
    let capacity = (total / 4)
        .min(available.saturating_sub(3072))
        .min(available / 2);
    let max = capacity / 256 * 256;
    let cap = |limit| (max >= 2048).then_some(max.min(limit));
    Budget {
        total,
        available,
        balanced: cap(4096),
        light: cap(2560),
    }
}

#[tauri::command]
pub fn memory_budget() -> Result<Budget, String> {
    let mut info = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: the initialized struct has the required size and lives through the call.
    if unsafe { GlobalMemoryStatusEx(&mut info) } == 0 {
        return Err("无法读取系统内存，已暂停检测。".into());
    }
    Ok(plan(info.ullTotalPhys >> 20, info.ullAvailPhys >> 20))
}

// Event driven: no polling, no process-wide memory trimming. Older runtimes
// without ICoreWebView2_19 retain their standard behavior.
pub fn set_active(view: &tauri::WebviewWindow, active: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;
    let target = if active {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    };
    let _ = view.with_webview(move |platform| {
        // SAFETY: Tauri runs this callback on the UI thread. All COM references
        // are owned for the duration of the callback and never cross threads.
        unsafe {
            let Ok(core) = platform.controller().CoreWebView2() else {
                return;
            };
            let Ok(api) = core.cast::<ICoreWebView2_19>() else {
                return;
            };
            let _ = api.SetMemoryUsageTargetLevel(target);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headroom_and_caps() {
        assert_eq!(plan(32768, 16384).balanced, Some(4096));
        assert_eq!(plan(32768, 16384).light, Some(2560));
        assert_eq!(plan(8192, 6144).balanced, Some(2048));
        assert_eq!(plan(32768, 5119).balanced, None);
        assert_eq!(plan(32768, 200).light, None);
        for available in (0..32768).step_by(37) {
            if let Some(heap) = plan(32768, available).balanced {
                assert!(heap + 3072 <= available && heap <= available / 2 && heap % 256 == 0);
            }
        }
    }
}
