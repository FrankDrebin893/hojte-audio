//! Typing a name in a host that keeps the keys (Windows).
//!
//! REAPER takes the space bar for play and stop even from a window that has the keyboard and
//! says it wants every key (`host_keys`): the window hears a letter, never the space. A
//! native text field is the one thing it leaves alone, so while a name is being typed a real
//! Windows `EDIT` control is made as a child of the editor's window, out of sight (outside the
//! window's area), and given the keyboard. The name is read from it every frame and written
//! back to it when the editor changes the name itself (the Space button). Enter and escape are
//! caught by the control and reported as `Typed::Done` and `Typed::Cancelled`. When the name
//! is no longer asked for (`sweep`, once a frame), the control is destroyed and the keyboard
//! goes back to the editor's window, where the space bar plays and stops again.
//!
//! Where there is no editor window to hold it (another system, the standalone's window, a
//! window without the keyboard yet) `take` answers `None` and `type_into` reads the key
//! events as it always did.

use nih_plug_egui::egui::Context;

use super::widgets::Typed;

/// Takes what was typed this frame into `text`, at most `max_chars` of it. `None`: no native
/// field is in use, read the key events. `Some(end)`: the field has it, and `end` is whether
/// the name was ended
pub fn take(ctx: &Context, text: &mut String, max_chars: usize) -> Option<Option<Typed>> {
    #[cfg(windows)]
    {
        imp::take(ctx, text, max_chars)
    }
    #[cfg(not(windows))]
    {
        let _ = (ctx, text, max_chars);
        None
    }
}

/// Where the caret and the selection of the name in the native field stand, as places between
/// characters: `(start, end)`, equal for a caret alone. `None` when no field is in use
pub fn selection() -> Option<(usize, usize)> {
    #[cfg(windows)]
    {
        imp::selection()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Puts the caret, or the selection from `anchor` to `focus`, in the native field (a click or a
/// drag on the name). Does nothing without a field
pub fn select(anchor: usize, focus: usize) {
    #[cfg(windows)]
    imp::select(anchor, focus);
    #[cfg(not(windows))]
    let _ = (anchor, focus);
}

/// Types `text` into the native field at the caret, over what is selected, as a key would
/// (the Space button). `false` when no field is in use and the caller must do it itself
pub fn insert(text: &str) -> bool {
    #[cfg(windows)]
    {
        imp::insert(text)
    }
    #[cfg(not(windows))]
    {
        let _ = text;
        false
    }
}

/// Is a native field holding the keyboard for a name
pub fn active() -> bool {
    #[cfg(windows)]
    {
        imp::active()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Once a frame, before anything is drawn: takes the field away when no name was asked for in
/// the frame before
pub fn sweep(ctx: &Context) {
    #[cfg(windows)]
    imp::sweep(ctx);
    #[cfg(not(windows))]
    let _ = ctx;
}

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::sync::Mutex;
    use std::time::Duration;

    use nih_plug_egui::egui::Context;

    use super::Typed;

    type Hwnd = isize;
    type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

    const GWLP_WNDPROC: i32 = -4;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const ES_AUTOHSCROLL: u32 = 0x0080;
    const WM_GETDLGCODE: u32 = 0x0087;
    const DLGC_WANTALLKEYS: isize = 0x0004;
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_CHAR: u32 = 0x0102;
    const EM_GETSEL: u32 = 0x00B0;
    const EM_SETSEL: u32 = 0x00B1;
    const EM_REPLACESEL: u32 = 0x00C2;
    const EM_SETLIMITTEXT: u32 = 0x00C5;
    const VK_RETURN: usize = 0x0D;
    const VK_ESCAPE: usize = 0x1B;

    #[link(name = "user32")]
    extern "system" {
        fn GetFocus() -> Hwnd;
        fn SetFocus(hwnd: Hwnd) -> Hwnd;
        fn GetClassNameW(hwnd: Hwnd, text: *mut u16, max: i32) -> i32;
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: Hwnd,
            menu: isize,
            instance: isize,
            param: isize,
        ) -> Hwnd;
        fn DestroyWindow(hwnd: Hwnd) -> i32;
        fn IsWindow(hwnd: Hwnd) -> i32;
        fn GetParent(hwnd: Hwnd) -> Hwnd;
        fn SendMessageW(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize;
        fn GetWindowTextLengthW(hwnd: Hwnd) -> i32;
        fn GetWindowTextW(hwnd: Hwnd, text: *mut u16, max: i32) -> i32;
        fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> i32;
        fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
        fn CallWindowProcW(prev: isize, hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize;
    }

    struct Field {
        hwnd: Hwnd,
        /// The editor's window the field is a child of
        parent: Hwnd,
        /// What the name was at the end of the last frame, here and in the field
        text: String,
        /// The last frame (pass) that asked for it
        seen: u64,
        /// The selection at the end of the last frame, in characters of `text`
        selection: (usize, usize),
    }

    static FIELD: Mutex<Option<Field>> = Mutex::new(None);
    // Set by the field's procedure on enter and on escape, taken by the next `take`
    static DONE: AtomicBool = AtomicBool::new(false);
    static CANCELLED: AtomicBool = AtomicBool::new(false);
    /// The control's own procedure, which ours calls for everything it does not catch
    static PREVIOUS: AtomicIsize = AtomicIsize::new(0);

    unsafe extern "system" fn proc_(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize {
        match (msg, w) {
            // A host's dialog takes enter (and escape) for itself unless the field says it
            // wants every key (`host_keys`)
            (WM_GETDLGCODE, _) => {
                let asked = CallWindowProcW(PREVIOUS.load(Ordering::SeqCst), hwnd, msg, w, l);
                return asked | DLGC_WANTALLKEYS;
            }
            // Either message of enter ends the name: a host may hand on only one of them
            (WM_KEYDOWN | WM_CHAR, VK_RETURN) => {
                DONE.store(true, Ordering::SeqCst);
                return 0;
            }
            (WM_KEYDOWN, VK_ESCAPE) => {
                CANCELLED.store(true, Ordering::SeqCst);
                return 0;
            }
            // The character of escape: a single-line control would beep at it
            (WM_CHAR, VK_ESCAPE) => return 0,
            _ => {}
        }
        CallWindowProcW(PREVIOUS.load(Ordering::SeqCst), hwnd, msg, w, l)
    }

    fn lock() -> std::sync::MutexGuard<'static, Option<Field>> {
        FIELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn is_baseview(hwnd: Hwnd) -> bool {
        let mut name = [0u16; 16];
        let len = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) };
        String::from_utf16_lossy(&name[..len.max(0) as usize]).starts_with("Baseview-")
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn read(hwnd: Hwnd) -> String {
        let len = unsafe { GetWindowTextLengthW(hwnd) }.max(0) as usize;
        let mut buffer = vec![0u16; len + 1];
        let got = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
        String::from_utf16_lossy(&buffer[..got.max(0) as usize])
    }

    fn write(hwnd: Hwnd, text: &str) {
        unsafe {
            SetWindowTextW(hwnd, wide(text).as_ptr());
            // The caret at the end (-1, -1 would only drop the selection and leave the caret in
            // front of the new text)
            let end = text.encode_utf16().count();
            SendMessageW(hwnd, EM_SETSEL, end, end as isize);
        }
    }

    /// The characters of `text` that `units` UTF-16 units of the control's text cover
    fn chars_in(text: &str, units: usize) -> usize {
        let mut used = 0;
        for (count, letter) in text.chars().enumerate() {
            if used >= units {
                return count;
            }
            used += letter.len_utf16();
        }
        text.chars().count()
    }

    /// The UTF-16 units that the first `chars` characters of `text` take in the control
    fn units_in(text: &str, chars: usize) -> usize {
        text.chars().take(chars).map(char::len_utf16).sum()
    }

    /// Where the control's caret and selection stand, in characters of `text`
    fn read_selection(hwnd: Hwnd, text: &str) -> (usize, usize) {
        let (mut start, mut end) = (0u32, 0u32);
        unsafe {
            SendMessageW(
                hwnd,
                EM_GETSEL,
                &mut start as *mut u32 as usize,
                &mut end as *mut u32 as isize,
            );
        }
        (chars_in(text, start as usize), chars_in(text, end as usize))
    }

    pub fn selection() -> Option<(usize, usize)> {
        lock().as_ref().map(|field| field.selection)
    }

    pub fn select(anchor: usize, focus: usize) {
        let mut guard = lock();
        let Some(field) = guard.as_mut() else { return };
        let count = field.text.chars().count();
        let (anchor, focus) = (anchor.min(count), focus.min(count));
        unsafe {
            SendMessageW(
                field.hwnd,
                EM_SETSEL,
                units_in(&field.text, anchor),
                units_in(&field.text, focus) as isize,
            );
        }
        field.selection = (anchor.min(focus), anchor.max(focus));
    }

    pub fn insert(text: &str) -> bool {
        let guard = lock();
        let Some(field) = guard.as_ref() else { return false };
        unsafe {
            SendMessageW(field.hwnd, EM_REPLACESEL, 1, wide(text).as_ptr() as isize);
        }
        true
    }

    fn destroy(field: Field) {
        unsafe {
            if IsWindow(field.hwnd) != 0 {
                DestroyWindow(field.hwnd);
            }
            // The keyboard goes back to the editor's window
            if IsWindow(field.parent) != 0 {
                SetFocus(field.parent);
            }
        }
        DONE.store(false, Ordering::SeqCst);
        CANCELLED.store(false, Ordering::SeqCst);
    }

    /// A field as a child of the editor's window, which is the window that holds the keyboard
    /// now. None when it is not (yet) one of ours
    fn make(text: &str, max_chars: usize, seen: u64) -> Option<Field> {
        let parent = unsafe { GetFocus() };
        if parent == 0 || !is_baseview(parent) {
            return None;
        }
        let class = wide("EDIT");
        let hwnd = unsafe {
            // Outside the area of the window: a child is clipped to it, so nothing shows
            CreateWindowExW(
                0,
                class.as_ptr(),
                wide("").as_ptr(),
                WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL,
                -400,
                -400,
                200,
                24,
                parent,
                0,
                0,
                0,
            )
        };
        if hwnd == 0 {
            return None;
        }
        unsafe {
            let previous = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
            PREVIOUS.store(previous, Ordering::SeqCst);
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc_ as WndProc as usize as isize);
            SendMessageW(hwnd, EM_SETLIMITTEXT, max_chars, 0);
            SetFocus(hwnd);
        }
        DONE.store(false, Ordering::SeqCst);
        CANCELLED.store(false, Ordering::SeqCst);
        write(hwnd, text);
        let end = text.chars().count();
        Some(Field { hwnd, parent, text: text.to_owned(), seen, selection: (end, end) })
    }

    pub fn active() -> bool {
        lock().as_ref().is_some_and(|field| unsafe { IsWindow(field.hwnd) } != 0)
    }

    pub fn sweep(ctx: &Context) {
        let now = ctx.cumulative_pass_nr();
        let mut guard = lock();
        let stale = match guard.as_ref() {
            Some(field) => (unsafe { IsWindow(field.hwnd) } == 0) || now > field.seen + 1,
            None => false,
        };
        if stale {
            if let Some(field) = guard.take() {
                destroy(field);
            }
        }
    }

    pub fn take(ctx: &Context, text: &mut String, max_chars: usize) -> Option<Option<Typed>> {
        let now = ctx.cumulative_pass_nr();
        let mut guard = lock();
        // A field of another editor window, or one whose window has gone, is not ours
        let usable = match guard.as_ref() {
            Some(field) => unsafe {
                IsWindow(field.hwnd) != 0 && GetParent(field.hwnd) == field.parent
            },
            None => false,
        };
        if !usable {
            if let Some(old) = guard.take() {
                destroy(old);
            }
        }
        if guard.is_none() {
            *guard = make(text, max_chars, now);
        }
        let field = guard.as_mut()?;
        field.seen = now;
        unsafe {
            if GetFocus() != field.hwnd {
                SetFocus(field.hwnd);
            }
        }
        if *text != field.text {
            // The editor changed the name itself (the Space button)
            write(field.hwnd, text);
        } else {
            let typed: String = read(field.hwnd)
                .chars()
                .filter(|letter| !letter.is_control())
                .take(max_chars)
                .collect();
            if typed != *text {
                *text = typed;
            }
        }
        field.text = text.clone();
        field.selection = read_selection(field.hwnd, &field.text);
        let end = if CANCELLED.swap(false, Ordering::SeqCst) {
            Some(Typed::Cancelled)
        } else if DONE.swap(false, Ordering::SeqCst) {
            Some(Typed::Done)
        } else {
            None
        };
        // Typing in the field wakes nothing in the editor: look again soon
        ctx.request_repaint_after(Duration::from_millis(33));
        Some(end)
    }
}
