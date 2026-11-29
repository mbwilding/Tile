//! The AppUserModelID a window is grouped under on the taskbar, which is the id a notification
//! names its app by.

use windows::Win32::{
    Foundation::HWND,
    Storage::EnhancedStorage::PKEY_AppUserModel_ID,
    System::Com::{
        CoTaskMemFree,
        StructuredStorage::{PropVariantClear, PropVariantToStringAlloc},
    },
    UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
};

use crate::devices::Com;

/// The AppUserModelID set on the top-level window `hwnd`, if its app set one. Store apps' frames
/// and most apps that post notifications set it; others are grouped by their program instead.
pub fn of_window(hwnd: isize) -> Option<String> {
    let _com = Com::init();
    // SAFETY: an invalid or closed `hwnd` makes the call fail rather than misbehave; the
    // PROPVARIANT is cleared and the string freed once read.
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(HWND(hwnd as _)).ok()?;
        let mut value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let text = PropVariantToStringAlloc(&value).ok();
        let _ = PropVariantClear(&mut value);
        let text = text?;
        let id = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as _));
        id.filter(|id| !id.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_no_id_for_a_missing_window() {
        assert_eq!(of_window(0), None);
    }
}
