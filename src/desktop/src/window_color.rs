//! GPUI leaves the macOS window's Metal layer untagged, so the compositor shows its
//! pixels in the display's own gamut: on a Display P3 panel every sRGB photo and
//! Transit colour comes out oversaturated. Everything the shell draws is sRGB
//! (decoded JPEG previews, raw-gpu's present pass, the design tokens), so the layer
//! is tagged sRGB and the compositor matches it to the display, as AppKit does for
//! the SwiftUI app.
use gpui::Window;

#[cfg(target_os = "macos")]
pub fn tag_srgb(window: &Window) {
    use objc2::{msg_send, rc::Retained, runtime::AnyObject, sel};
    use objc2_core_graphics::{kCGColorSpaceSRGB, CGColorSpace};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return;
    };
    let Some(srgb) = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })) else {
        return;
    };
    // SAFETY: GPUI's AppKit handle is its live NSView; `layer` and
    // `setColorspace:` are sent on the main thread that owns it.
    unsafe {
        let view = appkit.ns_view.as_ptr().cast::<AnyObject>();
        let layer: Option<Retained<AnyObject>> = msg_send![view, layer];
        if let Some(layer) = layer {
            let responds: bool = msg_send![&*layer, respondsToSelector: sel!(setColorspace:)];
            if responds {
                let _: () = msg_send![&*layer, setColorspace: &*srgb];
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn tag_srgb(_window: &Window) {}
