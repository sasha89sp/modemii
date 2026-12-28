use crate::state::AppState;
use std::sync::atomic::Ordering;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

pub struct TrayHandle {
    pub tray: TrayIcon<Wry>,
    pub status_item: MenuItem<Wry>,
}

fn build_fallback_rgba_image() -> Image<'static> {
    const W: usize = 32;
    const H: usize = 32;
    let mut rgba = vec![0u8; W * H * 4];
    for y in 0..H {
        for x in 0..W {
            let idx = (y * W + x) * 4;
            let dx = if x < 6 {
                6 - x
            } else if x >= W - 6 {
                x - (W - 7)
            } else {
                0
            };
            let dy = if y < 6 {
                6 - y
            } else if y >= H - 6 {
                y - (H - 7)
            } else {
                0
            };
            if dx * dx + dy * dy > 36 {
                continue;
            }
            let is_left_bar = (8..=11).contains(&x) && (7..=24).contains(&y);
            let is_right_bar = (20..=23).contains(&x) && (7..=24).contains(&y);
            let is_crossbar = (11..=20).contains(&x) && (14..=17).contains(&y);
            if is_left_bar || is_right_bar || is_crossbar {
                rgba[idx] = 0xFF;
                rgba[idx + 1] = 0xFF;
                rgba[idx + 2] = 0xFF;
                rgba[idx + 3] = 0xFF;
            } else {
                let shade = ((y * 18) / H) as u8;
                rgba[idx] = 0x06;
                rgba[idx + 1] = 0xB6u8.saturating_sub(shade / 2);
                rgba[idx + 2] = 0xD4u8.saturating_sub(shade);
                rgba[idx + 3] = 0xFF;
            }
        }
    }
    Image::new_owned(rgba, W as u32, H as u32)
}

pub fn show_main_window(app: &AppHandle<Wry>) {
    let mut should_max = false;
    if let Some(st) = app.try_state::<AppState>() {
        st.minimized_to_tray.store(false, Ordering::Relaxed);
        st.main_window_shown.store(true, Ordering::SeqCst);
        st.minimize_trim_seq.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut g) = st.inner.lock() {
            should_max = g.settings.remember_window_state
                && g.settings
                    .main_window_geo
                    .as_ref()
                    .map(|geo| geo.maximized)
                    .unwrap_or(false);
            g.activity.record(
                "INFO",
                "Tray",
                "",
                "",
                "Окно восстановлено из системного трея",
                None,
                None,
            );
        }
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        if should_max && !win.is_maximized().unwrap_or(false) {
            let _ = win.maximize();
        }
        let _ = win.show();
        let _ = win.set_focus();
    }
}

pub fn init_tray(app: &AppHandle<Wry>) -> tauri::Result<TrayHandle> {
    let status_item = MenuItem::with_id(
        app,
        "tray_status",
        "Модем: поиск... · SMS: 0",
        false,
        None::<&str>,
    )?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let show_item = MenuItem::with_id(
        app,
        "tray_show",
        "Открыть Huawei E173 Studio",
        true,
        None::<&str>,
    )?;
    let scan_item = MenuItem::with_id(
        app,
        "tray_scan",
        "Поиск модемов (COM)",
        true,
        None::<&str>,
    )?;
    let restart_item = MenuItem::with_id(
        app,
        "tray_restart",
        "Перезапустить программу",
        true,
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "tray_quit", "Выход", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &status_item,
            &sep1,
            &show_item,
            &scan_item,
            &restart_item,
            &sep2,
            &quit_item,
        ],
    )?;

    let icon = app
        .default_window_icon()
        .map(|img| Image::new_owned(img.rgba().to_vec(), img.width(), img.height()))
        .unwrap_or_else(build_fallback_rgba_image);

    let tray = TrayIconBuilder::with_id("main-tray")
        .icon(icon)
        .tooltip("Huawei E173 Studio")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| match ev.id.as_ref() {
            "tray_show" => show_main_window(app),
            "tray_scan" => {
                if let Some(st) = app.try_state::<AppState>() {
                    st.rescan_flag.store(true, Ordering::SeqCst);
                    if let Ok(mut g) = st.inner.lock() {
                        g.activity.record(
                            "INFO",
                            "Tray",
                            "",
                            "",
                            "Запрошен поиск модемов (COM) из меню трея",
                            None,
                            None,
                        );
                    }
                }
            }
            "tray_restart" => {
                if let Some(st) = app.try_state::<AppState>() {
                    let _ = crate::commands::settings_backup::trigger_app_restart(app, &st);
                }
            }
            "tray_quit" => {
                if let Some(st) = app.try_state::<AppState>() {
                    if let Ok(mut g) = st.inner.lock() {
                        g.activity.record(
                            "INFO",
                            "Tray",
                            "",
                            "",
                            "Выход из приложения через меню системного трея",
                            None,
                            None,
                        );
                    }
                    st.checkpoint_on_exit();
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    if let Some(st) = app.try_state::<AppState>() {
        if let Ok(mut g) = st.inner.lock() {
            g.tray_ready = true;
            g.activity.record(
                "INFO",
                "Tray",
                "",
                "",
                "Системный трей инициализирован (иконка + контекстное меню)",
                None,
                None,
            );
        }
    }

    Ok(TrayHandle { tray, status_item })
}

pub fn update_tray_summary(app: &AppHandle<Wry>) {
    let Some(tray_state) = app.try_state::<TrayHandle>() else {
        return;
    };
    let Some(st) = app.try_state::<AppState>() else {
        return;
    };
    let Ok(g) = st.inner.lock() else {
        return;
    };
    let unread = ["inbox"]
        .iter()
        .filter_map(|f| g.db.list_sms(f).ok())
        .flatten()
        .filter(|m| m.unread)
        .count();

    let status_line = if let Some(m) = g
        .modems
        .iter()
        .find(|m| m.id == g.active_modem_id)
        .or_else(|| g.modems.first())
    {
        format!(
            "Модем: {} ({}) · {} · SMS: {}",
            m.name,
            m.active_port,
            if m.online { "SIM OK" } else { "Нет SIM" },
            unread
        )
    } else {
        format!("Модем: не подключён · Непроч. SMS: {unread}")
    };

    let _ = tray_state.status_item.set_text(&status_line);
    let _ = tray_state
        .tray
        .set_tooltip(Some(&format!("Huawei E173 Studio\n{status_line}")));
}
