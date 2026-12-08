//! Keeping Start's list of apps (`shell:AppsFolder`) up to date.
//!
//! Windows only rebuilds the list in a process that hosts its app resolver, which is Explorer, or
//! a program named under `Winlogon\ShellPrograms` with `AppResolverHostProcess` set (see
//! `tile_platform::set_app_list_host`). [`start`] does there what Explorer does: it watches the
//! Start menu folders and builds the list.
//!
//! The interface is undocumented, read from the debug symbols of Windows 11 (build 26100). If an
//! update changes it, asking for it fails, which is logged, and the list goes stale as before.

use std::{ptr, thread};

use windows::{
    Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    },
    core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, interface},
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MSG, TranslateMessage,
};

use crate::win::context;

const START_MENU_CACHE: GUID = GUID::from_u128(0x660b90c8_73a9_4b58_8cae_355b7f55341b);

/// The two refreshes Explorer asks for when it starts. The first has to come first, or the
/// second is refused.
const EXPLORER_REFRESHES: [u32; 2] = [0x0c, 0x80c];

#[interface("ba5a92ae-bfd7-4916-854f-6b3a402b84a8")]
unsafe trait IStartMenuCache: IUnknown {
    fn _on_change_notify(&self);
    fn register_for_notifications(&self) -> HRESULT;
    fn _unregister_for_notifications(&self);
    fn _pause_notifications(&self);
    fn _resume_notifications(&self);
    fn _register_notify(&self);
    fn refresh_cache(&self, flags: u32) -> HRESULT;
}

/// Starts keeping the list on a thread of its own, unless Explorer is the shell and already does.
/// The thread runs for the life of the process.
pub fn start() {
    if crate::uwp::explorer_is_shell() {
        return;
    }
    let spawned = thread::Builder::new().name("app list".into()).spawn(|| {
        if let Err(e) = keep() {
            tracing::warn!("new apps won't show up in the launcher: {e}");
        }
    });
    if let Err(e) = spawned {
        tracing::warn!("couldn't start the app list thread: {e}");
    }
}

/// Registers for changes, builds the list and pumps the messages the changes arrive as.
fn keep() -> Result<(), String> {
    // SAFETY: this thread is new, and stays in the apartment for as long as it runs.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    context(com.ok(), "starting COM")?;
    // SAFETY: asks for an in-process object by an interface it either has or refuses.
    let created = unsafe { CoCreateInstance(&START_MENU_CACHE, None, CLSCTX_INPROC_SERVER) };
    let cache: IStartMenuCache = context(created, "opening the Start menu cache")?;
    // SAFETY: the methods are in the order of the interface with this id, and take no pointers.
    let watching = unsafe { cache.register_for_notifications() };
    context(watching.ok(), "watching the Start menu")?;
    for flags in EXPLORER_REFRESHES {
        // SAFETY: as above.
        let refreshed = unsafe { cache.refresh_cache(flags) };
        context(refreshed.ok(), "building the app list")?;
    }
    let mut message = MSG::default();
    // SAFETY: `message` is a valid, writable MSG for each call.
    while unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) } > 0 {
        // SAFETY: `message` was just filled in by GetMessageW.
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}
