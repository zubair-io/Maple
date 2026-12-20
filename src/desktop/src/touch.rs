//! Two fingers on a Windows touchscreen pinch and pan the photo. Left to Windows, a
//! screen pinch reaches the window as whole Ctrl + wheel notches (a zoom in steps) and a
//! two-finger pan as nothing GPUI reads, so the window reads the two contacts itself and
//! hands Preview and the editor the same pinch a touchpad sends: magnification from the
//! fingers' spread, location from their midpoint, which also pans.
use gpui::{Context, Window};

use crate::app::Browser;

#[cfg(windows)]
pub use platform::listen;
#[cfg(windows)]
pub(crate) use platform::show_canvas;

#[cfg(not(windows))]
pub fn listen(_window: &mut Window, _cx: &mut Context<Browser>) {}

#[cfg(not(windows))]
pub(crate) fn show_canvas(_shown: bool) {}

#[cfg(windows)]
impl Browser {
    fn touch_pinch(
        &mut self,
        event: &gpui::PinchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::app::Mode;
        if event.phase == gpui::TouchPhase::Started {
            // The first finger down was also a mouse press; the pinch takes over from it,
            // and a swipe it had begun springs back rather than turning the page.
            self.cancel_swipe(window, cx);
            self.end_preview_pan(window, cx);
            self.end_editor_pan(window, cx);
        }
        match self.mode {
            Mode::Preview => self.preview_pinch(event, window, cx),
            Mode::Edit => self.editor_pinch(event, window, cx),
            Mode::Browse => {}
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::cell::{Cell, RefCell};

    use futures::{channel::mpsc, StreamExt};
    use gpui::{px, Context, Modifiers, PinchEvent, TouchPhase, Window};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_shell::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Gdi::ScreenToClient,
        UI::{
            HiDpi::GetDpiForWindow,
            Input::{
                Pointer::{GetPointerInfo, GetPointerType, POINTER_INFO},
                Touch::{CloseGestureInfoHandle, GetGestureInfo, GESTUREINFO, HGESTUREINFO},
            },
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::{
                POINTER_INPUT_TYPE, PT_TOUCH, WM_GESTURE, WM_POINTERCAPTURECHANGED, WM_POINTERDOWN,
                WM_POINTERUP, WM_POINTERUPDATE,
            },
        },
    };

    use crate::app::Browser;

    const SUBCLASS_ID: usize = 0x4d54;
    const GID_END: u32 = 2;
    /// Fingers closer than this give no steady spread to measure a pinch from.
    const SHORTEST_SPREAD: f32 = 8.0;

    #[derive(Clone, Copy)]
    struct Contact {
        id: u32,
        at: (f32, f32),
    }

    #[derive(Clone, Copy)]
    struct Pinch {
        phase: TouchPhase,
        at: (f32, f32),
        magnification: f64,
    }

    struct Fingers {
        contacts: [Option<Contact>; 2],
        start_spread: Option<f32>,
        magnification: f64,
        /// Windows' own gesture for these fingers, swallowed until it ends so it adds no
        /// Ctrl + wheel notches.
        quieting_gesture: bool,
        pinches: mpsc::UnboundedSender<Pinch>,
    }

    thread_local! {
        static FINGERS: RefCell<Option<Fingers>> = const { RefCell::new(None) };
        static CANVAS_SHOWN: Cell<bool> = const { Cell::new(false) };
    }

    /// Whether a photo canvas fills the window; elsewhere Windows keeps its own gestures.
    pub(crate) fn show_canvas(shown: bool) {
        CANVAS_SHOWN.with(|cell| cell.set(shown));
    }

    /// Reads two-finger touches for the window's life.
    pub fn listen(window: &mut Window, cx: &mut Context<Browser>) {
        let Ok(handle) = HasWindowHandle::window_handle(&*window) else {
            return;
        };
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return;
        };
        let hwnd = HWND(win32.hwnd.get() as *mut _);
        let (sender, mut pinches) = mpsc::unbounded();
        FINGERS.with(|fingers| {
            *fingers.borrow_mut() = Some(Fingers {
                contacts: [None; 2],
                start_spread: None,
                magnification: 1.0,
                quieting_gesture: false,
                pinches: sender,
            })
        });
        // SAFETY: the window is GPUI's live top-level window on this thread; the
        // subclass lives as long as it does.
        if !unsafe { SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, 0) }.as_bool() {
            crate::diag::log("touch: the window could not be subclassed");
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let mut last = 1.0_f64;
            while let Some(pinch) = pinches.next().await {
                let before = if pinch.phase == TouchPhase::Started {
                    1.0
                } else {
                    last
                };
                last = pinch.magnification;
                let event = PinchEvent {
                    position: gpui::point(px(pinch.at.0), px(pinch.at.1)),
                    delta: (pinch.magnification / before - 1.0) as f32,
                    modifiers: Modifiers::default(),
                    phase: pinch.phase,
                };
                let applied =
                    this.update_in(cx, |this, window, cx| this.touch_pinch(&event, window, cx));
                if applied.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    unsafe extern "system" fn subclass(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        let swallowed = match message {
            WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERCAPTURECHANGED => {
                // Every contact still reaches Windows whole: its default handling must see
                // each pointer from down to up, so only the gesture it makes is dropped.
                pointer(hwnd, message, (wparam.0 & 0xffff) as u32);
                false
            }
            WM_GESTURE => quiet_gesture(lparam),
            _ => false,
        };
        if swallowed {
            LRESULT(0)
        } else {
            // SAFETY: passes the message on unchanged to GPUI's window procedure.
            unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
        }
    }

    fn pointer(hwnd: HWND, message: u32, id: u32) {
        let mut kind = POINTER_INPUT_TYPE::default();
        // SAFETY: `id` is the pointer this message is about.
        if unsafe { GetPointerType(id, &mut kind) }.is_err() || kind != PT_TOUCH {
            return;
        }
        let at = match message {
            WM_POINTERUP | WM_POINTERCAPTURECHANGED => None,
            _ => client_point(hwnd, id),
        };
        FINGERS.with(|fingers| {
            if let Some(fingers) = fingers.borrow_mut().as_mut() {
                fingers.touch(id, at);
            }
        });
    }

    fn quiet_gesture(lparam: LPARAM) -> bool {
        FINGERS.with(|fingers| {
            let mut fingers = fingers.borrow_mut();
            let Some(fingers) = fingers.as_mut().filter(|fingers| fingers.quieting_gesture) else {
                return false;
            };
            let handle = HGESTUREINFO(lparam.0 as *mut _);
            let mut info = GESTUREINFO {
                cbSize: std::mem::size_of::<GESTUREINFO>() as u32,
                ..Default::default()
            };
            // SAFETY: the handle is this message's; the window that handles the gesture
            // reads it and then closes it.
            let read = unsafe { GetGestureInfo(handle, &mut info) }.is_ok();
            if !read || info.dwID == GID_END {
                fingers.quieting_gesture = false;
            }
            let _ = unsafe { CloseGestureInfoHandle(handle) };
            true
        })
    }

    /// The contact's position in GPUI's logical pixels.
    fn client_point(hwnd: HWND, id: u32) -> Option<(f32, f32)> {
        let mut info = POINTER_INFO::default();
        // SAFETY: `id` is a live pointer; the info and point are written in place.
        unsafe { GetPointerInfo(id, &mut info) }.ok()?;
        let mut point = POINT {
            x: info.ptPixelLocation.x,
            y: info.ptPixelLocation.y,
        };
        if !unsafe { ScreenToClient(hwnd, &mut point) }.as_bool() {
            return None;
        }
        let scale = unsafe { GetDpiForWindow(hwnd) }.max(1) as f32 / 96.0;
        Some((point.x as f32 / scale, point.y as f32 / scale))
    }

    impl Fingers {
        /// `at` is `None` once the contact has lifted; true while the contacts pinch.
        fn touch(&mut self, id: u32, at: Option<(f32, f32)>) -> bool {
            let pinching = self.start_spread.is_some();
            let slot = self
                .contacts
                .iter()
                .position(|c| c.is_some_and(|c| c.id == id));
            let Some(at) = at else {
                if let Some(slot) = slot {
                    if pinching {
                        self.send(TouchPhase::Ended);
                        self.start_spread = None;
                    }
                    self.contacts[slot] = None;
                }
                return false;
            };
            match slot.or_else(|| self.contacts.iter().position(Option::is_none)) {
                Some(slot) => self.contacts[slot] = Some(Contact { id, at }),
                None => return pinching && CANVAS_SHOWN.with(Cell::get),
            }
            let Some(spread) = self.spread() else {
                return false;
            };
            match self.start_spread {
                None if spread >= SHORTEST_SPREAD && CANVAS_SHOWN.with(Cell::get) => {
                    self.start_spread = Some(spread);
                    self.magnification = 1.0;
                    self.quieting_gesture = true;
                    self.send(TouchPhase::Started);
                    true
                }
                None => false,
                Some(start) => {
                    self.magnification = f64::from(spread / start);
                    self.send(TouchPhase::Moved);
                    true
                }
            }
        }

        fn spread(&self) -> Option<f32> {
            let [Some(a), Some(b)] = self.contacts else {
                return None;
            };
            Some((a.at.0 - b.at.0).hypot(a.at.1 - b.at.1))
        }

        fn send(&self, phase: TouchPhase) {
            let [Some(a), Some(b)] = self.contacts else {
                return;
            };
            let at = ((a.at.0 + b.at.0) / 2.0, (a.at.1 + b.at.1) / 2.0);
            let _ = self.pinches.unbounded_send(Pinch {
                phase,
                at,
                magnification: self.magnification,
            });
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn fingers() -> (Fingers, mpsc::UnboundedReceiver<Pinch>) {
            let (pinches, received) = mpsc::unbounded();
            let fingers = Fingers {
                contacts: [None; 2],
                start_spread: None,
                magnification: 1.0,
                quieting_gesture: false,
                pinches,
            };
            (fingers, received)
        }

        #[test]
        fn two_fingers_spreading_apart_pinch_from_their_midpoint() {
            show_canvas(true);
            let (mut fingers, mut received) = fingers();
            assert!(!fingers.touch(1, Some((100.0, 100.0))));
            assert!(fingers.touch(2, Some((200.0, 100.0))));
            assert!(fingers.touch(2, Some((300.0, 100.0))));
            assert!(!fingers.touch(1, None));
            assert!(!fingers.touch(2, None));
            let phases: Vec<_> = std::iter::from_fn(|| received.try_recv().ok())
                .map(|pinch| (pinch.phase, pinch.at, pinch.magnification))
                .collect();
            assert_eq!(
                phases,
                [
                    (TouchPhase::Started, (150.0, 100.0), 1.0),
                    (TouchPhase::Moved, (200.0, 100.0), 2.0),
                    (TouchPhase::Ended, (200.0, 100.0), 2.0),
                ]
            );
            assert!(fingers.quieting_gesture);
        }

        #[test]
        fn outside_the_canvas_windows_keeps_its_gestures() {
            show_canvas(false);
            let (mut fingers, mut received) = fingers();
            fingers.touch(1, Some((100.0, 100.0)));
            assert!(!fingers.touch(2, Some((200.0, 100.0))));
            assert!(received.try_recv().is_err());
        }
    }
}
