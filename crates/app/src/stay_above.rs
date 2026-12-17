//! Keeps one of the app's windows above another, as the settings window above the main one, and
//! fades a window in as it opens. GPUI has neither option, so this talks to each platform's window
//! system directly.

#[cfg(target_os = "macos")]
use std::time::Duration;

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// A window's native handle, read while that window is being updated, so it can be used from
/// another window's update.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NativeWindow(RawWindowHandle);

impl NativeWindow {
  pub(crate) fn of(window: &Window) -> Option<Self> {
    // Named in full: `Window` has its own `window_handle`, which returns GPUI's handle.
    HasWindowHandle::window_handle(window)
      .ok()
      .map(|handle| Self(handle.as_raw()))
  }
}

/// Keeps `child` above `parent` for as long as both are open. On macOS the child also moves with
/// the parent, as every macOS child window does; on Windows it moves on its own. Both windows
/// must still be open.
pub(crate) fn keep_above(child: NativeWindow, parent: NativeWindow) {
  match (child.0, parent.0) {
    #[cfg(target_os = "macos")]
    (RawWindowHandle::AppKit(child), RawWindowHandle::AppKit(parent)) => {
      add_child_window(child.ns_view, parent.ns_view)
    }
    #[cfg(windows)]
    (RawWindowHandle::Win32(child), RawWindowHandle::Win32(parent)) => {
      set_owner(child.hwnd, parent.hwnd)
    }
    _ => {}
  }
}

/// Fades `window` in from fully transparent over `duration`, the whole window with its frame. Call
/// it as the window opens; a zero duration, as when the system reduces motion, leaves it as it is.
/// Windows animates a window that opens by itself, so this is macOS only.
#[cfg(target_os = "macos")]
pub(crate) fn fade_in(window: NativeWindow, duration: Duration) {
  if let RawWindowHandle::AppKit(handle) = window.0
    && !duration.is_zero()
  {
    fade_in_window(handle.ns_view, duration.as_secs_f64());
  }
}

/// Makes the window of `child_view` a child of the window of `parent_view`, ordered above it.
#[cfg(target_os = "macos")]
fn add_child_window(
  child_view: std::ptr::NonNull<std::ffi::c_void>,
  parent_view: std::ptr::NonNull<std::ffi::c_void>,
) {
  use std::ffi::{c_char, c_void};

  type Id = *mut c_void;
  type Sel = *const c_void;
  type SendId = unsafe extern "C" fn(Id, Sel) -> Id;
  type SendAddChild = unsafe extern "C" fn(Id, Sel, Id, isize);
  /// `NSWindowAbove` in `NSWindowOrderingMode`.
  const ORDERED_ABOVE: isize = 1;

  #[link(name = "objc")]
  unsafe extern "C" {
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
  }

  // SAFETY: `objc_msgSend` is called through pointers cast to the exact signature of each message
  // sent: `-[NSView window]` takes nothing and returns an object, and
  // `-[NSWindow addChildWindow:ordered:]` takes an object and an `NSInteger`. Both views belong to
  // windows of this app that the caller has just read them from, on the main thread.
  unsafe {
    let send_id = std::mem::transmute::<unsafe extern "C" fn(), SendId>(objc_msgSend);
    let send_add_child = std::mem::transmute::<unsafe extern "C" fn(), SendAddChild>(objc_msgSend);
    let window = sel_registerName(c"window".as_ptr());
    let child = send_id(child_view.as_ptr(), window);
    let parent = send_id(parent_view.as_ptr(), window);
    if child.is_null() || parent.is_null() {
      return;
    }
    let add_child = sel_registerName(c"addChildWindow:ordered:".as_ptr());
    send_add_child(parent, add_child, child, ORDERED_ABOVE);
  }
}

/// Makes `parent` the owner of `child`, which keeps `child` above it and hides it with it.
#[cfg(windows)]
fn set_owner(child: std::num::NonZeroIsize, parent: std::num::NonZeroIsize) {
  /// The owner window's slot for `SetWindowLongPtrW`.
  const GWLP_HWNDPARENT: i32 = -8;

  #[link(name = "user32")]
  unsafe extern "system" {
    fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
  }

  // SAFETY: both handles are live top-level windows of this process, read by the caller from
  // their GPUI windows on the UI thread. Setting the owner changes only stacking and minimizing.
  unsafe {
    SetWindowLongPtrW(child.get(), GWLP_HWNDPARENT, parent.get());
  }
}

/// Sets the window of `view` fully transparent and animates it back to opaque over `seconds`.
#[cfg(target_os = "macos")]
fn fade_in_window(view: std::ptr::NonNull<std::ffi::c_void>, seconds: f64) {
  use std::ffi::{CStr, c_char, c_void};

  type Id = *mut c_void;
  type Sel = *const c_void;
  type SendId = unsafe extern "C" fn(Id, Sel) -> Id;
  type SendVoid = unsafe extern "C" fn(Id, Sel);
  type SendFloat = unsafe extern "C" fn(Id, Sel, f64);

  #[link(name = "objc")]
  unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
  }

  // SAFETY: `objc_msgSend` is called through pointers cast to the exact signature of each message
  // sent: `-[NSView window]`, `-[NSWindow animator]` and `+[NSAnimationContext currentContext]`
  // take nothing and return an object; `+beginGrouping` and `+endGrouping` take and return
  // nothing; `-setAlphaValue:` and `-[NSAnimationContext setDuration:]` take a `CGFloat` or an
  // `NSTimeInterval`, both `f64`. The view belongs to a window of this app that the caller has
  // just read it from, on the main thread.
  unsafe {
    let send_id = std::mem::transmute::<unsafe extern "C" fn(), SendId>(objc_msgSend);
    let send_void = std::mem::transmute::<unsafe extern "C" fn(), SendVoid>(objc_msgSend);
    let send_float = std::mem::transmute::<unsafe extern "C" fn(), SendFloat>(objc_msgSend);
    let selector = |name: &CStr| sel_registerName(name.as_ptr());

    let window = send_id(view.as_ptr(), selector(c"window"));
    if window.is_null() {
      return;
    }
    send_float(window, selector(c"setAlphaValue:"), 0.0);
    let context_class = objc_getClass(c"NSAnimationContext".as_ptr());
    send_void(context_class, selector(c"beginGrouping"));
    let context = send_id(context_class, selector(c"currentContext"));
    send_float(context, selector(c"setDuration:"), seconds);
    let animator = send_id(window, selector(c"animator"));
    send_float(animator, selector(c"setAlphaValue:"), 1.0);
    send_void(context_class, selector(c"endGrouping"));
  }
}
