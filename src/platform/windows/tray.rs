use anyhow::Result;
use tray_icon::menu::{Menu, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// Builds a crisp 32x32 Fluent Blue (#0078D4) rounded badge with white "H" glyph in memory.
fn build_fallback_rgba_icon() -> Result<Icon> {
    const W: usize = 32;
    const H: usize = 32;
    let mut rgba = vec![0u8; W * H * 4];

    for y in 0..H {
        for x in 0..W {
            let idx = (y * W + x) * 4;
            // Rounded square corners (radius ~6px)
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

            // Crisp white "H" glyph centered inside 32x32 badge
            let is_left_bar = (8..=11).contains(&x) && (7..=24).contains(&y);
            let is_right_bar = (20..=23).contains(&x) && (7..=24).contains(&y);
            let is_crossbar = (11..=20).contains(&x) && (14..=17).contains(&y);

            if is_left_bar || is_right_bar || is_crossbar {
                rgba[idx] = 0xFF;
                rgba[idx + 1] = 0xFF;
                rgba[idx + 2] = 0xFF;
                rgba[idx + 3] = 0xFF;
            } else {
                // Fluent Blue (#0078D4) with subtle top-to-bottom depth
                let shade = ((y * 18) / H) as u8;
                rgba[idx] = 0x00;
                rgba[idx + 1] = 0x78u8.saturating_sub(shade / 2);
                rgba[idx + 2] = 0xD4u8.saturating_sub(shade);
                rgba[idx + 3] = 0xFF;
            }
        }
    }

    Ok(Icon::from_rgba(rgba, W as u32, H as u32)?)
}

/// System tray controller (`tray-icon`) supporting left-click restore and `Показать` / `Выход` menu.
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

        // Build crisp 32x32 Fluent Blue "H" badge directly via Icon::from_rgba (guaranteed CI-safe on Windows)
        let icon = build_fallback_rgba_icon()?;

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
