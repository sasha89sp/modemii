use anyhow::Result;
use tray_icon::menu::{Menu, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// System tray controller (`tray-icon`) supporting `Показать` and `Выход` menu items.
pub struct SystemTrayController {
    _tray: TrayIcon,
    pub show_id: tray_icon::menu::MenuId,
    pub quit_id: tray_icon::menu::MenuId,
}

impl SystemTrayController {
    pub fn init() -> Result<Self> {
        let menu = Menu::new();
        let show_item = MenuItem::new("Показать", true, None);
        let quit_item = MenuItem::new("Выход", true, None);
        let show_id = show_item.id().clone();
        let quit_id = quit_item.id().clone();
        menu.append(&show_item)?;
        menu.append(&quit_item)?;

        // Generate 16x16 Fluent Blue (#0078D4) RGBA tray icon in memory (no external asset files needed)
        let mut rgba = Vec::with_capacity(16 * 16 * 4);
        for _ in 0..(16 * 16) {
            rgba.extend_from_slice(&[0x00, 0x78, 0xD4, 0xFF]);
        }
        let icon = Icon::from_rgba(rgba, 16, 16)?;

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Huawei E173 Studio")
            .with_icon(icon)
            .build()?;

        Ok(Self {
            _tray: tray,
            show_id,
            quit_id,
        })
    }
}
