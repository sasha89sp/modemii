//! Windows Desktop SMS forwarding via Clipboard, `tg://` deep link, or window activation + `SendInput`.
//! Always checks workstation lock and verifies the foreground window matches the target before pasting.

use crate::platform::windows::alerts::{copy_text_to_clipboard, read_text_from_clipboard};
use crate::platform::DesktopForwardRequest;
use anyhow::{anyhow, Result};
use std::ffi::c_void;
use std::thread;
use std::time::Duration;

const INPUT_KEYBOARD: u32 = 1;
const KEYEVENTF_KEYUP: u32 = 0x0002;
const VK_CONTROL: u16 = 0x11;
const VK_RETURN: u16 = 0x0D;
const VK_V: u16 = 0x56;
const SW_RESTORE: i32 = 9;
const SW_SHOWNORMAL: i32 = 1;
const DESKTOP_SWITCHDESKTOP: u32 = 0x0100;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

#[allow(dead_code)]
#[repr(C)]
#[derive(Copy, Clone)]
struct MouseInput {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct KeybdInput {
    w_vk: u16,
    w_scan: u16,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
union InputUnion {
    #[allow(dead_code)]
    mi: MouseInput,
    ki: KeybdInput,
}

#[repr(C)]
struct Input {
    input_type: u32,
    u: InputUnion,
}

#[repr(C)]
struct EnumCtx {
    exe_filter_lc: String,
    title_filter_lc: String,
    found_hwnd: isize,
}

#[link(name = "user32")]
extern "system" {
    fn OpenInputDesktop(dw_flags: u32, f_inherit: i32, dw_desired_access: u32) -> *mut c_void;
    fn CloseDesktop(h_desktop: *mut c_void) -> i32;
    fn EnumWindows(lp_enum_func: unsafe extern "system" fn(isize, isize) -> i32, l_param: isize) -> i32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn BringWindowToTop(hwnd: isize) -> i32;
    fn GetForegroundWindow() -> isize;
    fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, lpdw_process_id: *mut u32) -> u32;
    fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
    fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> *mut c_void;
    fn QueryFullProcessImageNameW(
        h_process: *mut c_void,
        dw_flags: u32,
        lp_exe_name: *mut u16,
        lpdw_size: *mut u32,
    ) -> i32;
    fn CloseHandle(h_object: *mut c_void) -> i32;
    fn GetCurrentThreadId() -> u32;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: isize,
        lp_operation: *const u16,
        lp_file: *const u16,
        lp_parameters: *const u16,
        lp_directory: *const u16,
        n_show_cmd: i32,
    ) -> isize;
}

fn to_wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Returns `true` when the interactive desktop is locked (Win+L, UAC secure desktop, etc.).
fn is_workstation_locked() -> bool {
    unsafe {
        let desk = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
        if desk.is_null() {
            return true;
        }
        let _ = CloseDesktop(desk);
        false
    }
}

fn window_title(hwnd: isize) -> String {
    let mut buf = [0u16; 512];
    let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn window_exe_name(hwnd: isize) -> String {
    let mut pid: u32 = 0;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if pid == 0 {
        return String::new();
    }
    unsafe {
        let proc_h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc_h.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc_h, 0, buf.as_mut_ptr(), &mut size);
        let _ = CloseHandle(proc_h);
        if ok == 0 || size == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..size as usize]);
        full.rsplit(['\\', '/']).next().unwrap_or("").to_string()
    }
}

fn matches_filters(hwnd: isize, exe_filter_lc: &str, title_filter_lc: &str) -> bool {
    if !exe_filter_lc.is_empty() {
        let exe = window_exe_name(hwnd).to_lowercase();
        if !exe.contains(exe_filter_lc) {
            return false;
        }
    }
    if !title_filter_lc.is_empty() {
        let title = window_title(hwnd).to_lowercase();
        if !title.contains(title_filter_lc) {
            return false;
        }
    }
    true
}

unsafe extern "system" fn enum_windows_proc(hwnd: isize, l_param: isize) -> i32 {
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let ctx = &mut *(l_param as *mut EnumCtx);
    let title = window_title(hwnd);
    if title.trim().is_empty() {
        return 1;
    }
    if matches_filters(hwnd, &ctx.exe_filter_lc, &ctx.title_filter_lc) {
        ctx.found_hwnd = hwnd;
        return 0;
    }
    1
}

fn find_target_window(exe_filter: &str, title_filter: &str) -> Option<isize> {
    let mut ctx = EnumCtx {
        exe_filter_lc: exe_filter.trim().to_lowercase(),
        title_filter_lc: title_filter.trim().to_lowercase(),
        found_hwnd: 0,
    };
    if ctx.exe_filter_lc.is_empty() && ctx.title_filter_lc.is_empty() {
        return None;
    }
    unsafe {
        let _ = EnumWindows(enum_windows_proc, &mut ctx as *mut EnumCtx as isize);
    }
    if ctx.found_hwnd != 0 {
        Some(ctx.found_hwnd)
    } else {
        None
    }
}

fn activate_window(hwnd: isize) -> bool {
    unsafe {
        if IsIconic(hwnd) != 0 {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        if SetForegroundWindow(hwnd) != 0 {
            return true;
        }
        let fg = GetForegroundWindow();
        let fg_tid = if fg != 0 {
            GetWindowThreadProcessId(fg, std::ptr::null_mut())
        } else {
            0
        };
        let cur_tid = GetCurrentThreadId();
        let target_tid = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
        if fg_tid != 0 && fg_tid != cur_tid {
            let _ = AttachThreadInput(cur_tid, fg_tid, 1);
        }
        if target_tid != 0 && target_tid != cur_tid {
            let _ = AttachThreadInput(cur_tid, target_tid, 1);
        }
        let _ = BringWindowToTop(hwnd);
        let ok = SetForegroundWindow(hwnd) != 0;
        if target_tid != 0 && target_tid != cur_tid {
            let _ = AttachThreadInput(cur_tid, target_tid, 0);
        }
        if fg_tid != 0 && fg_tid != cur_tid {
            let _ = AttachThreadInput(cur_tid, fg_tid, 0);
        }
        ok || GetForegroundWindow() == hwnd
    }
}

fn key_input(vk: u16, key_up: bool) -> Input {
    Input {
        input_type: INPUT_KEYBOARD,
        u: InputUnion {
            ki: KeybdInput {
                w_vk: vk,
                w_scan: 0,
                dw_flags: if key_up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dw_extra_info: 0,
            },
        },
    }
}

fn send_ctrl_vk(vk: u16) -> Result<()> {
    let inputs = [
        key_input(VK_CONTROL, false),
        key_input(vk, false),
        key_input(vk, true),
        key_input(VK_CONTROL, true),
    ];
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<Input>() as i32,
        )
    };
    if sent != inputs.len() as u32 {
        return Err(anyhow!("SendInput отправил только {sent}/{} событий", inputs.len()));
    }
    Ok(())
}

fn send_enter() -> Result<()> {
    let inputs = [key_input(VK_RETURN, false), key_input(VK_RETURN, true)];
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<Input>() as i32,
        )
    };
    if sent != inputs.len() as u32 {
        return Err(anyhow!("SendInput(Enter) отправил только {sent}/2 событий"));
    }
    Ok(())
}

/// Converts `@username`, `username`, or `+79991234567` into a validated `tg://resolve?...` URI.
pub fn normalize_telegram_deeplink(target: &str) -> Result<String> {
    let raw = target.trim();
    if raw.is_empty() {
        return Err(anyhow!("Не указан получатель Telegram (@username или номер телефона)"));
    }
    if raw.starts_with("tg://resolve?") {
        return Ok(raw.to_string());
    }
    let clean = raw.trim_start_matches('@');
    let digits: String = clean.chars().filter(|c| c.is_ascii_digit()).collect();
    if clean.starts_with('+')
        || (digits.len() >= 7 && clean.chars().all(|c| c.is_ascii_digit() || matches!(c, ' ' | '-' | '(' | ')')))
    {
        if digits.len() < 7 || digits.len() > 15 {
            return Err(anyhow!("Некорректный номер телефона для tg://: {raw}"));
        }
        return Ok(format!("tg://resolve?phone={digits}"));
    }
    if clean.len() < 3
        || clean.len() > 64
        || !clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(anyhow!("Некорректный @username для tg://: {raw}"));
    }
    Ok(format!("tg://resolve?domain={clean}"))
}

fn open_deeplink(uri: &str) -> Result<()> {
    let op = to_wide_nul("open");
    let file = to_wide_nul(uri);
    let rc = unsafe {
        ShellExecuteW(
            0,
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if rc <= 32 {
        return Err(anyhow!("ShellExecuteW не смог открыть {uri} (код {rc})"));
    }
    Ok(())
}

fn foreground_matches(exe_filter: &str, title_filter: &str) -> bool {
    let fg = unsafe { GetForegroundWindow() };
    if fg == 0 {
        return false;
    }
    matches_filters(
        fg,
        &exe_filter.trim().to_lowercase(),
        &title_filter.trim().to_lowercase(),
    )
}

fn paste_with_clipboard_backup(
    text: &str,
    exe_verify: &str,
    title_verify: &str,
    auto_send: bool,
) -> Result<String> {
    if !foreground_matches(exe_verify, title_verify) {
        let fg = unsafe { GetForegroundWindow() };
        let fg_exe = if fg != 0 { window_exe_name(fg) } else { "нет".to_string() };
        let fg_title = if fg != 0 { window_title(fg) } else { "нет".to_string() };
        return Err(anyhow!(
            "Вставка отменена: активное окно не совпадает с целью (сейчас: {fg_exe} / «{fg_title}»)"
        ));
    }

    let prev_clip = read_text_from_clipboard().ok();
    copy_text_to_clipboard(text)?;
    thread::sleep(Duration::from_millis(35));

    let paste_res = send_ctrl_vk(VK_V);
    if paste_res.is_ok() {
        thread::sleep(Duration::from_millis(150));
        if auto_send {
            if foreground_matches(exe_verify, title_verify) {
                let _ = send_enter();
                thread::sleep(Duration::from_millis(150));
            } else {
                // Restore clipboard before returning safety error.
                if let Some(old) = prev_clip {
                    let _ = copy_text_to_clipboard(&old);
                }
                return Err(anyhow!("Фокус окна изменился перед Enter — сообщение оставлено черновиком"));
            }
        }
    }

    if let Some(old) = prev_clip {
        let _ = copy_text_to_clipboard(&old);
    }

    paste_res?;
    Ok(if auto_send {
        "вставлено и отправлено (Enter)".to_string()
    } else {
        "вставлено как черновик".to_string()
    })
}

/// Executes desktop SMS forwarding safely on Windows.
pub fn execute_desktop_forward(req: &DesktopForwardRequest) -> Result<String> {
    let delay = Duration::from_millis(req.delay_ms.clamp(100, 5000) as u64);

    match req.mode.as_str() {
        "clipboard_only" => {
            copy_text_to_clipboard(&req.text)?;
            Ok("скопировано в буфер обмена".to_string())
        }
        "telegram_deeplink" => {
            if is_workstation_locked() {
                return Err(anyhow!("Экран Windows заблокирован — отправка через Telegram Desktop отменена"));
            }
            let uri = normalize_telegram_deeplink(&req.target)?;
            open_deeplink(&uri)?;
            thread::sleep(delay);
            if !foreground_matches("telegram.exe", "") {
                if let Some(hwnd) = find_target_window("telegram.exe", "") {
                    let _ = activate_window(hwnd);
                    thread::sleep(Duration::from_millis(200));
                }
            }
            let note = paste_with_clipboard_backup(&req.text, "telegram.exe", "", req.auto_send)?;
            Ok(format!("Telegram ({}): {note}", req.target.trim()))
        }
        "window_match" => {
            if is_workstation_locked() {
                return Err(anyhow!("Экран Windows заблокирован — вставка в окно отменена"));
            }
            let exe = req.exe_filter.trim();
            let title = req.title_filter.trim();
            if exe.is_empty() && title.is_empty() {
                return Err(anyhow!("Не указано имя процесса (.exe) или заголовок окна"));
            }
            // When switching Firefox pinned tabs by index, locate browser by exe first so background tab title doesn't hide the window.
            let search_title = if req.browser_tab_index >= 1 && req.browser_tab_index <= 8 && !exe.is_empty() {
                ""
            } else {
                title
            };
            let hwnd = find_target_window(exe, search_title).ok_or_else(|| {
                anyhow!("Целевое окно не найдено (exe=«{exe}», заголовок=«{title}»)")
            })?;
            if !activate_window(hwnd) {
                return Err(anyhow!("Не удалось вывести целевое окно на передний план"));
            }
            thread::sleep(delay);

            if req.browser_tab_index >= 1 && req.browser_tab_index <= 8 {
                let vk_digit = 0x30u16 + u16::from(req.browser_tab_index);
                send_ctrl_vk(vk_digit)?;
                thread::sleep(Duration::from_millis(250));
            }

            let note = paste_with_clipboard_backup(&req.text, exe, title, req.auto_send)?;
            let label = if !title.is_empty() { title } else { exe };
            Ok(format!("Окно «{label}»: {note}"))
        }
        other => Err(anyhow!("Неизвестный режим доставки: {other}")),
    }
}
