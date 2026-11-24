use tile_core::{MonitorId, MonitorInfo, Rect};
use winsafe::{self as w, prelude::*};

/// A Win32 rectangle as a [`Rect`].
pub const fn rect(r: w::RECT) -> Rect {
    Rect::from_ltrb(r.left, r.top, r.right, r.bottom)
}

/// A monitor's id. Windows hands out new monitor handles when a display is unplugged, wakes from
/// sleep or is reconnected, so the id comes from the hardware path (model and port) and survives
/// that; the handle is the fallback for a monitor with no path or one that shares its path.
fn id_of(hmon: &w::HMONITOR, device: &str, taken: &[MonitorInfo]) -> MonitorId {
    let handle = MonitorId(hmon.ptr() as isize);
    let Some(key) =
        tile_sys::monitor_interface(device).and_then(|path| tile_config::monitor_key(&path))
    else {
        return handle;
    };
    // FNV-1a, which unlike `DefaultHasher` gives the same value on every run.
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    // Handles are small aligned values, so the top bit keeps the two kinds apart.
    let id = MonitorId((hash | 1 << 63) as isize);
    if taken.iter().any(|m| m.id == id) {
        handle
    } else {
        id
    }
}

/// All connected monitors, ordered left to right, then top to bottom.
pub fn monitors() -> Vec<MonitorInfo> {
    let mut out = Vec::new();
    let result = w::HDC::NULL.EnumDisplayMonitors(None, |hmon: w::HMONITOR, _, _| {
        match hmon.GetMonitorInfo() {
            Ok(info) => {
                let id = id_of(&hmon, &info.szDevice(), &out);
                out.push(MonitorInfo {
                    id,
                    rect: rect(info.rcMonitor),
                    work_area: rect(info.rcWork),
                });
            }
            Err(e) => tracing::warn!("GetMonitorInfo failed: {e}"),
        }
        true
    });
    if let Err(e) = result {
        tracing::error!("EnumDisplayMonitors failed: {e}");
    }
    out.sort_by_key(|m| (m.rect.x, m.rect.y));
    out
}

/// The hardware path of every monitor, which names its model and port; see
/// `tile_config::monitor_key`. Monitors Windows can't name are left out.
pub fn monitor_paths() -> Vec<(MonitorId, String)> {
    let mut ids = Vec::new();
    let mut out = Vec::new();
    let _ = w::HDC::NULL.EnumDisplayMonitors(None, |hmon: w::HMONITOR, _, _| {
        if let Ok(info) = hmon.GetMonitorInfo() {
            let device = info.szDevice();
            let id = id_of(&hmon, &device, &ids);
            ids.push(MonitorInfo {
                id,
                rect: Rect::default(),
                work_area: Rect::default(),
            });
            if let Some(path) = tile_sys::monitor_interface(&device) {
                out.push((id, path));
            }
        }
        true
    });
    out
}
