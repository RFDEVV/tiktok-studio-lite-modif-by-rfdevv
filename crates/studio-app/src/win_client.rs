//! Measures the title bar and borders of a window so "Auto-crop" can keep only the
//! game / app area (the client rectangle) when capturing a window.

/// Pixels to cut from [left, top, right, bottom] so only the client area remains.
pub fn client_insets(hwnd: u64) -> Option<[f32; 4]> {
    imp::client_insets(hwnd)
}

/// Window handle stored in a layer payload (number or numeric string).
pub fn hwnd_from_json(v: &serde_json::Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
        .filter(|h| *h != 0)
}

/// Turns frame / client rectangles (all in screen pixels) into crop insets.
/// Screen position of the mouse cursor in physical pixels (Windows only).
pub fn cursor_pos() -> Option<(i32, i32)> {
    imp::cursor_pos()
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn insets_from_rects(
    frame: [i32; 4],
    client_origin: (i32, i32),
    client_size: (i32, i32),
) -> Option<[f32; 4]> {
    let l = (client_origin.0 - frame[0]).max(0);
    let t = (client_origin.1 - frame[1]).max(0);
    let r = (frame[2] - (client_origin.0 + client_size.0)).max(0);
    let b = (frame[3] - (client_origin.1 + client_size.1)).max(0);
    let (fw, fh) = (frame[2] - frame[0], frame[3] - frame[1]);
    if fw < 64 || fh < 64 || client_size.0 < 32 || client_size.1 < 32 {
        return None;
    }
    // A bogus rect (minimised window, off-screen) must never crop most of the picture.
    if l + r > fw * 2 / 5 || t + b > fh * 2 / 5 {
        return None;
    }
    Some([l as f32, t as f32, r as f32, b as f32])
}

#[cfg(windows)]
mod imp {
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowRect(h: isize, r: *mut Rect) -> i32;
        fn GetClientRect(h: isize, r: *mut Rect) -> i32;
        fn ClientToScreen(h: isize, p: *mut Point) -> i32;
        fn IsWindow(h: isize) -> i32;
        fn IsIconic(h: isize) -> i32;
        fn GetCursorPos(p: *mut Point) -> i32;
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmGetWindowAttribute(h: isize, attr: u32, out: *mut std::ffi::c_void, size: u32)
        -> i32;
    }

    pub fn cursor_pos() -> Option<(i32, i32)> {
        let mut p = Point::default();
        // SAFETY: out-pointer to a local struct; failure is reported by a zero return.
        (unsafe { GetCursorPos(&raw mut p) } != 0).then_some((p.x, p.y))
    }

    pub fn client_insets(hwnd: u64) -> Option<[f32; 4]> {
        let h = hwnd as isize;
        // SAFETY: all calls take a window handle and valid out-pointers to local structs;
        // an invalid handle makes them fail with a zero return, which is checked.
        unsafe {
            if IsWindow(h) == 0 || IsIconic(h) != 0 {
                return None;
            }
            let mut frame = Rect::default();
            // DWMWA_EXTENDED_FRAME_BOUNDS = 9: the visible frame without the shadow.
            if DwmGetWindowAttribute(
                h,
                9,
                (&raw mut frame).cast::<std::ffi::c_void>(),
                std::mem::size_of::<Rect>() as u32,
            ) != 0
                && GetWindowRect(h, &raw mut frame) == 0
            {
                return None;
            }
            let mut client = Rect::default();
            if GetClientRect(h, &raw mut client) == 0 {
                return None;
            }
            let mut origin = Point::default();
            if ClientToScreen(h, &raw mut origin) == 0 {
                return None;
            }
            super::insets_from_rects(
                [frame.left, frame.top, frame.right, frame.bottom],
                (origin.x, origin.y),
                (client.right - client.left, client.bottom - client.top),
            )
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn cursor_pos() -> Option<(i32, i32)> {
        None
    }

    pub fn client_insets(_hwnd: u64) -> Option<[f32; 4]> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_bar_and_borders_are_measured() {
        // 1280x720 client inside a window with a 31px title bar and 1px borders.
        let frame = [100, 100, 1382, 852];
        let ins = insets_from_rects(frame, (101, 131), (1280, 720)).unwrap();
        assert_eq!(ins, [1.0, 31.0, 1.0, 1.0]);
    }

    #[test]
    fn borderless_windows_need_no_crop_and_bogus_rects_are_rejected() {
        let frame = [0, 0, 1920, 1080];
        assert_eq!(
            insets_from_rects(frame, (0, 0), (1920, 1080)).unwrap(),
            [0.0; 4]
        );
        assert!(insets_from_rects(frame, (900, 500), (200, 200)).is_none());
        assert!(insets_from_rects([0, 0, 10, 10], (0, 0), (10, 10)).is_none());
    }

    #[test]
    fn hwnd_parses_from_number_or_string() {
        assert_eq!(hwnd_from_json(&serde_json::json!(1234)), Some(1234));
        assert_eq!(hwnd_from_json(&serde_json::json!("5678")), Some(5678));
        assert_eq!(hwnd_from_json(&serde_json::json!("x")), None);
        assert_eq!(hwnd_from_json(&serde_json::json!(0)), None);
    }
}
