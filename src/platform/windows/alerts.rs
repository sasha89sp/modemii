use anyhow::{anyhow, Result};
use std::ffi::c_void;
use std::path::PathBuf;

const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x0002;
const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;

#[repr(C)]
struct OpenFileNameW {
    l_struct_size: u32,
    hwnd_owner: isize,
    h_instance: isize,
    lpstr_filter: *const u16,
    lpstr_custom_filter: *mut u16,
    n_max_cust_filter: u32,
    n_filter_index: u32,
    lpstr_file: *mut u16,
    n_max_file: u32,
    lpstr_file_title: *mut u16,
    n_max_file_title: u32,
    lpstr_initial_dir: *const u16,
    lpstr_title: *const u16,
    flags: u32,
    n_file_offset: u16,
    n_file_extension: u16,
    lpstr_def_ext: *const u16,
    l_cust_data: isize,
    lpfn_hook: isize,
    lp_template_name: *const u16,
    pv_reserved: *mut c_void,
    dw_reserved: u32,
    flags_ex: u32,
}

#[link(name = "user32")]
extern "system" {
    fn MessageBeep(utype: u32) -> i32;
    fn OpenClipboard(hwnd_new_owner: isize) -> i32;
    fn EmptyClipboard() -> i32;
    fn GetClipboardData(u_format: u32) -> *mut c_void;
    fn SetClipboardData(u_format: u32, h_mem: *mut c_void) -> *mut c_void;
    fn CloseClipboard() -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> *mut c_void;
    fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(h_mem: *mut c_void) -> i32;
    fn GlobalFree(h_mem: *mut c_void) -> *mut c_void;
}

#[link(name = "comdlg32")]
extern "system" {
    fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32;
}

/// Plays a standard Windows notification chime (MB_ICONASTERISK) without blocking.
pub fn play_alert_beep() {
    unsafe {
        let _ = MessageBeep(0x0000_0040);
    }
}

/// Copies UTF-8 text to the Windows clipboard as CF_UNICODETEXT.
pub fn copy_text_to_clipboard(text: &str) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        if OpenClipboard(0) == 0 {
            return Err(anyhow!("Не удалось открыть буфер обмена Windows"));
        }
        let _ = EmptyClipboard();
        let h_mem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if h_mem.is_null() {
            let _ = CloseClipboard();
            return Err(anyhow!("Не удалось выделить память для буфера обмена"));
        }
        let ptr = GlobalLock(h_mem) as *mut u16;
        if ptr.is_null() {
            let _ = GlobalFree(h_mem);
            let _ = CloseClipboard();
            return Err(anyhow!("Ошибка блокировки памяти буфера обмена"));
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(h_mem);

        if SetClipboardData(CF_UNICODETEXT, h_mem).is_null() {
            let _ = GlobalFree(h_mem);
            let _ = CloseClipboard();
            return Err(anyhow!("Ошибка записи текста в буфер обмена Windows"));
        }
        let _ = CloseClipboard();
    }
    Ok(())
}

/// Reads UTF-8 text from the Windows clipboard (`CF_UNICODETEXT`) safely with length cap.
pub fn read_text_from_clipboard() -> Result<String> {
    const MAX_CLIPBOARD_CHARS: usize = 32_768;
    unsafe {
        if OpenClipboard(0) == 0 {
            return Err(anyhow!("Не удалось открыть буфер обмена Windows"));
        }
        let h_mem = GetClipboardData(CF_UNICODETEXT);
        if h_mem.is_null() {
            let _ = CloseClipboard();
            return Ok(String::new());
        }
        let ptr = GlobalLock(h_mem) as *const u16;
        if ptr.is_null() {
            let _ = CloseClipboard();
            return Err(anyhow!("Ошибка чтения памяти буфера обмена"));
        }
        let mut len = 0usize;
        while len < MAX_CLIPBOARD_CHARS && *ptr.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        let text = String::from_utf16_lossy(slice);
        let _ = GlobalUnlock(h_mem);
        let _ = CloseClipboard();
        Ok(text)
    }
}

/// Opens the native Windows file picker filtered to `.wav` audio files.
pub fn pick_wav_file_dialog() -> Option<PathBuf> {
    let filter: Vec<u16> = "WAV аудиофайлы (*.wav)\0*.wav\0Все файлы (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Импорт WAV-файла в UserData/Sounds/\0"
        .encode_utf16()
        .collect();
    let mut file_buf = vec![0u16; 1024];

    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: 0,
        h_instance: 0,
        lpstr_filter: filter.as_ptr(),
        lpstr_custom_filter: std::ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: file_buf.as_mut_ptr(),
        n_max_file: file_buf.len() as u32,
        lpstr_file_title: std::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: std::ptr::null(),
        lpstr_title: title.as_ptr(),
        flags: OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: std::ptr::null(),
        l_cust_data: 0,
        lpfn_hook: 0,
        lp_template_name: std::ptr::null(),
        pv_reserved: std::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let nul = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    let path_str = String::from_utf16_lossy(&file_buf[..nul]);
    if path_str.trim().is_empty() {
        None
    } else {
        Some(PathBuf::from(path_str))
    }
}
