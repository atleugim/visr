//! The Dock icon when Visr runs outside `Visr.app`, as from `cargo run`, where macOS finds no icon
//! of its own and shows a generic one.

/// The rounded icon at 512 px, made by `scripts/icons.sh`.
const ICON: &[u8] = include_bytes!("../../../packaging/macos/dock.png");

/// Shows Visr's icon in the Dock when there is no app bundle around the executable. Inside
/// `Visr.app` it does nothing: an image set here would replace the bundle's adaptive icon, which
/// follows the dark, clear and tinted icon styles. Call it on the main thread once the app runs.
pub(crate) fn show_icon_outside_bundle() {
  use std::ffi::{c_char, c_void};

  type Id = *mut c_void;
  type Sel = *const c_void;
  type SendId = unsafe extern "C" fn(Id, Sel) -> Id;
  type SendBytes = unsafe extern "C" fn(Id, Sel, *const c_void, usize) -> Id;
  type SendObject = unsafe extern "C" fn(Id, Sel, Id) -> Id;
  type SendSetObject = unsafe extern "C" fn(Id, Sel, Id);

  #[link(name = "objc")]
  unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
  }

  // SAFETY: `objc_msgSend` is called through pointers cast to the exact signature of each message
  // sent: `+mainBundle`, `-bundleIdentifier`, `+alloc` and `+sharedApplication` take nothing and
  // return an object; `+[NSData dataWithBytes:length:]` takes a pointer and an `NSUInteger`, and
  // reads `ICON`, which lives as long as the program; `-[NSImage initWithData:]` takes an object
  // and returns an object or nil; `-[NSApplication setApplicationIconImage:]` takes an object.
  // The caller runs this on the main thread, as AppKit requires, after GPUI made the application.
  unsafe {
    let send_id = std::mem::transmute::<unsafe extern "C" fn(), SendId>(objc_msgSend);
    let send_bytes = std::mem::transmute::<unsafe extern "C" fn(), SendBytes>(objc_msgSend);
    let send_object = std::mem::transmute::<unsafe extern "C" fn(), SendObject>(objc_msgSend);
    let send_set_object =
      std::mem::transmute::<unsafe extern "C" fn(), SendSetObject>(objc_msgSend);
    let class = |name: &std::ffi::CStr| objc_getClass(name.as_ptr());
    let selector = |name: &std::ffi::CStr| sel_registerName(name.as_ptr());

    let bundle = send_id(class(c"NSBundle"), selector(c"mainBundle"));
    if !send_id(bundle, selector(c"bundleIdentifier")).is_null() {
      return;
    }
    let data = send_bytes(
      class(c"NSData"),
      selector(c"dataWithBytes:length:"),
      ICON.as_ptr().cast(),
      ICON.len(),
    );
    let image = send_id(class(c"NSImage"), selector(c"alloc"));
    let image = send_object(image, selector(c"initWithData:"), data);
    if image.is_null() {
      return;
    }
    // The image is never released: the Dock shows it for as long as the app runs.
    let app = send_id(class(c"NSApplication"), selector(c"sharedApplication"));
    send_set_object(app, selector(c"setApplicationIconImage:"), image);
  }
}
