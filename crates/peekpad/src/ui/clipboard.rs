//! 富文本剪贴板：Windows 下同时写入 CF_UNICODETEXT 与 "HTML Format"（CF_HTML），
//! 让粘贴到 Excel 时带上格式；由 std 直接调用系统 DLL，不引入额外依赖。

pub fn set_rich(_text: &str, _html: &str) -> bool {
    #[cfg(windows)]
    {
        imp::set_rich(_text, _html)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::time::Duration;

    type Handle = *mut c_void;
    type Bool = i32;
    type Uint = u32;
    type Lpcwstr = *const u16;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(hwnd: Handle) -> Bool;
        fn CloseClipboard() -> Bool;
        fn EmptyClipboard() -> Bool;
        fn RegisterClipboardFormatW(name: Lpcwstr) -> Uint;
        fn SetClipboardData(format: Uint, mem: Handle) -> Handle;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(flags: Uint, bytes: usize) -> Handle;
        fn GlobalLock(mem: Handle) -> *mut c_void;
        fn GlobalUnlock(mem: Handle) -> Bool;
    }

    const GMEM_MOVEABLE: Uint = 0x0002;
    const CF_UNICODETEXT: Uint = 13;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn cf_html_payload(html: &str) -> String {
        let prefix = "<html><body>\r\n<!--StartFragment-->";
        let suffix = "<!--EndFragment-->\r\n</body></html>";
        let template = format!(
            "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n",
            0, 0, 0, 0
        );
        let header_len = template.len();
        let start_html = header_len;
        let start_frag = start_html + prefix.len();
        let end_frag = start_frag + html.len();
        let end_html = end_frag + suffix.len();
        let header = format!(
            "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n",
            start_html, end_html, start_frag, end_frag
        );
        format!("{header}{prefix}{html}{suffix}")
    }

    fn put_bytes(bytes: &[u8], format: Uint) -> bool {
        unsafe {
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if mem.is_null() {
                return false;
            }
            let ptr = GlobalLock(mem);
            if ptr.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
            let _ = GlobalUnlock(mem);
            !SetClipboardData(format, mem).is_null()
        }
    }

    pub fn set_rich(text: &str, html: &str) -> bool {
        let text_wide = wide(&text.replace('\n', "\r\n"));
        let format_name = wide("HTML Format");
        let cf_html = unsafe { RegisterClipboardFormatW(format_name.as_ptr()) };
        if cf_html == 0 {
            return false;
        }
        let payload = cf_html_payload(html);
        let mut opened = false;
        for _ in 0..12 {
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                opened = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if !opened {
            return false;
        }
        let ok = unsafe {
            if EmptyClipboard() == 0 {
                false
            } else {
                let text_bytes: Vec<u8> = text_wide
                    .iter()
                    .flat_map(|unit| unit.to_ne_bytes())
                    .collect();
                let text_ok = put_bytes(&text_bytes, CF_UNICODETEXT);
                let html_ok = put_bytes(payload.as_bytes(), cf_html);
                text_ok && html_ok
            }
        };
        unsafe {
            CloseClipboard();
        }
        ok
    }
}
