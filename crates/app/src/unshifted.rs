//! What a key types without Shift, on the keyboard layout in use. GPUI only says what it typed with
//! it: Ctrl+Shift+/ arrives as Ctrl+?.

/// The character the key being pressed types without Shift, when with it it types `shifted`.
/// `None` when the system can't tell. Call it while the key press is being handled.
#[cfg(target_os = "macos")]
pub(crate) fn unshifted(shifted: char) -> Option<char> {
  use std::ffi::{c_char, c_void};

  type Id = *mut c_void;
  type Sel = *const c_void;
  type SendId = unsafe extern "C" fn(Id, Sel) -> Id;
  type SendCount = unsafe extern "C" fn(Id, Sel) -> usize;
  type SendWithFlags = unsafe extern "C" fn(Id, Sel, usize) -> Id;
  type SendCharacterAt = unsafe extern "C" fn(Id, Sel, usize) -> u16;

  /// `NSEventTypeKeyDown`.
  const KEY_DOWN: usize = 10;
  /// `NSEventModifierFlagShift`.
  const SHIFT: usize = 1 << 17;
  /// `NSEventModifierFlagCommand`.
  const COMMAND: usize = 1 << 20;

  #[link(name = "objc")]
  unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
  }

  // SAFETY: `objc_msgSend` is called through pointers cast to the exact signature of each message
  // sent: `+[NSApplication sharedApplication]` and `-currentEvent` take nothing and return an
  // object; `-[NSEvent type]` and `-[NSString length]` take nothing and return an `NSUInteger`;
  // `-[NSEvent charactersByApplyingModifiers:]` takes an `NSUInteger` and returns a string or nil;
  // `-[NSString characterAtIndex:]` takes an `NSUInteger` below the length, which is checked, and
  // returns a `unichar`. Asking an event that isn't a key's for its characters raises an exception,
  // so its type is checked first. Keys are handled on the main thread, which these need.
  unsafe {
    let send_id = std::mem::transmute::<unsafe extern "C" fn(), SendId>(objc_msgSend);
    let send_count = std::mem::transmute::<unsafe extern "C" fn(), SendCount>(objc_msgSend);
    let send_with_flags =
      std::mem::transmute::<unsafe extern "C" fn(), SendWithFlags>(objc_msgSend);
    let send_character_at =
      std::mem::transmute::<unsafe extern "C" fn(), SendCharacterAt>(objc_msgSend);

    let app = send_id(
      objc_getClass(c"NSApplication".as_ptr()),
      sel_registerName(c"sharedApplication".as_ptr()),
    );
    let event = send_id(app, sel_registerName(c"currentEvent".as_ptr()));
    if event.is_null() || send_count(event, sel_registerName(c"type".as_ptr())) != KEY_DOWN {
      return None;
    }
    let typed_with = |flags| {
      let selector = sel_registerName(c"charactersByApplyingModifiers:".as_ptr());
      let text = send_with_flags(event, selector, flags);
      if text.is_null() || send_count(text, sel_registerName(c"length".as_ptr())) != 1 {
        return None;
      }
      let unit = send_character_at(text, sel_registerName(c"characterAtIndex:".as_ptr()), 0);
      char::from_u32(u32::from(unit))
    };
    // GPUI takes the characters of a layout that isn't Latin from the one it uses with Cmd.
    [0, COMMAND]
      .into_iter()
      .find(|layout| typed_with(SHIFT | layout) == Some(shifted))
      .and_then(typed_with)
      .filter(|typed| !typed.is_control())
  }
}

#[cfg(windows)]
pub(crate) fn unshifted(shifted: char) -> Option<char> {
  /// `MAPVK_VK_TO_CHAR`.
  const KEY_TO_CHARACTER: u32 = 2;
  /// Set for a dead key, whose character is in the rest.
  const DEAD_KEY: u32 = 1 << 31;

  #[link(name = "user32")]
  unsafe extern "system" {
    fn VkKeyScanW(character: u16) -> i16;
    fn MapVirtualKeyW(code: u32, kind: u32) -> u32;
  }

  let character = u16::try_from(u32::from(shifted)).ok()?;
  // SAFETY: both take and return plain numbers, accept any value, and only read the layout.
  let typed = unsafe {
    // The key in the low byte and the modifiers in the high one: 1 is Shift alone.
    let [key, modifiers] = VkKeyScanW(character).to_le_bytes();
    if modifiers != 1 {
      return None;
    }
    MapVirtualKeyW(u32::from(key), KEY_TO_CHARACTER)
  };
  char::from_u32(typed & !DEAD_KEY)
    .map(|typed| typed.to_ascii_lowercase())
    .filter(|typed| !typed.is_control())
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(crate) fn unshifted(_shifted: char) -> Option<char> {
  None
}
