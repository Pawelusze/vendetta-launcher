use gpui::Window;

#[cfg(target_os = "macos")]
use objc::{class, msg_send, runtime::Object, sel, sel_impl};

#[cfg(target_os = "macos")]
fn ns_window_from(window: &Window) -> Option<*mut Object> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return None;
    };
    let view = appkit.ns_view.as_ptr() as *mut Object;
    let ns_window: *mut Object = unsafe { msg_send![view, window] };
    (!ns_window.is_null()).then_some(ns_window)
}

pub fn force_dark_appearance(window: &Window) {
    #[cfg(target_os = "macos")]
    if let Some(ns_window) = ns_window_from(window) {
        unsafe {
            let name: *mut Object = msg_send![
                class!(NSString),
                stringWithUTF8String: c"NSAppearanceNameDarkAqua".as_ptr()
            ];
            let appearance: *mut Object = msg_send![class!(NSAppearance), appearanceNamed: name];
            if !appearance.is_null() {
                let _: () = msg_send![ns_window, setAppearance: appearance];
            }
        }
    }
}

pub fn restore_window(window: &mut Window) {
    #[cfg(target_os = "macos")]
    if let Some(ns_window) = ns_window_from(window) {
        unsafe {
            let sender: *mut Object = std::ptr::null_mut();
            let _: () = msg_send![ns_window, deminiaturize: sender];
        }
    }
    window.activate_window();
}
