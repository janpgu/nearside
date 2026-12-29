use super::Layout;
use nearside::automation::{self, Step};
use windows::Win32::{
    Foundation::HWND,
    Globalization::{GetLocaleInfoW, LOCALE_SLOCALIZEDDISPLAYNAME},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::GetWindowThreadProcessId},
};

fn translate(handle: HKL, scan: u8, shift: bool, alt_gr: bool) -> Option<char> {
    let mut state = [0; 256];
    if shift {
        state[VK_SHIFT.0 as usize] = 0x80;
        state[VK_LSHIFT.0 as usize] = 0x80;
    }
    if alt_gr {
        for key in [VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU] {
            state[key.0 as usize] = 0x80;
        }
    }
    let scan = u32::from(scan);
    let mut out = [0; 8];
    // SAFETY: Windows supplied the layout. Both buffers are live and sized
    // by the binding. Bit 2 leaves the user's dead-key state unchanged.
    let count = unsafe {
        let vk = MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK_EX, Some(handle));
        if vk == 0 {
            return None;
        }
        ToUnicodeEx(vk, scan, &state, &mut out, 4, Some(handle))
    };
    // Negative results are dead keys. Never send a partial composition.
    if count != 1 {
        return None;
    }
    char::from_u32(out[0].into())
}

fn mapping(handle: HKL) -> Layout {
    Layout::build(|scan, shift, alt_gr| translate(handle, scan, shift, alt_gr))
}

fn installed() -> Vec<HKL> {
    // SAFETY: The first call asks for the buffer size. The second receives
    // a writable slice, which also bounds the result if the list changes.
    unsafe {
        let count = GetKeyboardLayoutList(None).max(0) as usize;
        let mut layouts = vec![HKL::default(); count];
        if count > 0 {
            let n = GetKeyboardLayoutList(Some(&mut layouts)).max(0) as usize;
            layouts.truncate(n);
        }
        layouts.retain(|h| !h.0.is_null());
        layouts
    }
}

fn name(handle: HKL) -> String {
    let mut buffer = [0; 128];
    // SAFETY: The low word of an HKL is its input language. The binding
    // passes the length of the live output slice to Windows.
    let n = unsafe {
        GetLocaleInfoW(
            handle.0 as u32 & 0xffff,
            LOCALE_SLOCALIZEDDISPLAYNAME,
            Some(&mut buffer),
        )
    };
    let language = if n > 1 {
        String::from_utf16_lossy(&buffer[..n as usize - 1])
    } else {
        "Keyboard".into()
    };
    let row: String = (0x10..=0x15)
        .filter_map(|scan| translate(handle, scan, false, false))
        .collect();
    format!("{language} · {row}")
}

#[tauri::command]
pub fn keyboard_layouts() -> Vec<(String, String)> {
    let mut choices = Vec::new();
    for handle in installed() {
        let layout = mapping(handle);
        let id = layout.id();
        if !layout.0.is_empty() && !choices.iter().any(|(known, _)| known == &id) {
            choices.push((id, name(handle)));
        }
    }
    choices
}

pub fn paste(window: HWND, selection: Option<&str>, text: &str) -> Result<Vec<Step>, &'static str> {
    match selection {
        None => {
            // SAFETY: Query the mirror's UI thread, not the Bluetooth worker.
            let thread = unsafe { GetWindowThreadProcessId(window, None) };
            if thread == 0 {
                return Err("Focus the mirror and try again.");
            }
            let handle = unsafe { GetKeyboardLayout(thread) };
            if handle.0.is_null() {
                return Err("Windows keyboard layout unavailable.");
            }
            mapping(handle).steps(text)
        }
        Some("us") => automation::text_steps(text)
            .map_err(|_| "Use up to 128 printable US characters, or use Shared clipboard."),
        Some(id) => installed()
            .into_iter()
            .map(mapping)
            .find(|layout| layout.id() == id)
            .ok_or("Keyboard layout unavailable. Choose a layout in Preferences.")?
            .steps(text),
    }
}

#[test]
fn active_windows_layout_can_be_selected_again() {
    // SAFETY: Zero requests this thread's current layout without switching it.
    let handle = unsafe { GetKeyboardLayout(0) };
    assert!(!handle.0.is_null());
    let id = mapping(handle).id();
    assert!(keyboard_layouts().iter().any(|(key, _)| key == &id));
    let window = HWND::default();
    assert_eq!(paste(window, Some(&id), " ").unwrap().len(), 1);
    assert!(paste(window, Some("missing"), " ").is_err());
    assert_eq!(paste(window, Some("us"), "Z@").unwrap().len(), 2);
}
