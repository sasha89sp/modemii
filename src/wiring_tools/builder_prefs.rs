use crate::app_state::{auto_tile_builder_items, merge_builder_with_defaults, AppRuntime};
use crate::core::storage::BuilderPresetConfig;
use crate::core::voice_service::VoiceService;
use crate::AppStore;
use chrono::Local;
use std::sync::atomic::Ordering;

pub fn wire_prefs_and_builder(store: &AppStore<'_>, state: &AppRuntime) {
    // ---- 11. Settings Persistence + Theme Sync + Audio/Power + Popup Tests ----
    {
        let st = state.clone();
        store.on_save_all_settings(move |dt, mt, ac, br, pp, ss, sp, ds, cr| {
            st.touch_activity();
            if let Ok(mut s) = st.settings.lock() {
                s.dark_theme = dt;
                if s.theme_mode != "system" {
                    s.theme_mode = if dt { "dark".into() } else { "light".into() };
                }
                s.minimize_to_tray = mt;
                s.auto_connect = ac;
                s.baud_rate = br.trim().parse::<u32>().unwrap_or(115200).clamp(9600, 921600);
                s.preferred_at_port = pp.trim().to_string();
                s.sms_sound_enabled = ss;
                s.sms_popup_enabled = sp;
                s.delete_sms_from_modem = ds;
                s.call_ringtone_enabled = cr;
            }
            let res = st.save_settings_now();
            let eff_dark = st.effective_dark_theme();
            st.set_all_dark_theme(eff_dark);
            st.apply_settings_all();
            let msg = match res {
                Ok(()) => "Настройки сохранены в UserData/settings.json".into(),
                Err(e) => format!("Ошибка сохранения: {e}"),
            };
            st.for_each_store(|s| s.set_settings_save_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_save_advanced_settings(move |sms_vol, call_vol, p_act, p_idle, p_tray, p_nosim| {
            st.touch_activity();
            if let Ok(mut s) = st.settings.lock() {
                s.sms_sound_volume = sms_vol.trim().parse::<u8>().unwrap_or(80).min(100);
                s.call_ringtone_volume = call_vol.trim().parse::<u8>().unwrap_or(85).min(100);
                s.poll_active_sec = p_act.trim().parse::<u64>().unwrap_or(5).clamp(2, 300);
                s.poll_idle_sec = p_idle.trim().parse::<u64>().unwrap_or(15).clamp(5, 600);
                s.poll_tray_sec = p_tray.trim().parse::<u64>().unwrap_or(30).clamp(5, 600);
                s.poll_no_sim_sec = p_nosim.trim().parse::<u64>().unwrap_or(60).clamp(10, 600);
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_cycle_sms_sound_file(move || {
            st.touch_activity();
            let mut choices = vec![String::new()];
            choices.extend(VoiceService::list_wav_files(&st.storage.sounds_dir()));
            if let Ok(mut s) = st.settings.lock() {
                let pos = choices.iter().position(|c| c == &s.sms_sound_file).unwrap_or(0);
                s.sms_sound_file = choices[(pos + 1) % choices.len()].clone();
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_cycle_call_ringtone_file(move || {
            st.touch_activity();
            let mut choices = vec![String::new()];
            choices.extend(VoiceService::list_wav_files(&st.storage.sounds_dir()));
            if let Ok(mut s) = st.settings.lock() {
                let pos = choices
                    .iter()
                    .position(|c| c == &s.call_ringtone_file)
                    .unwrap_or(0);
                s.call_ringtone_file = choices[(pos + 1) % choices.len()].clone();
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_test_sms_sound(move || {
            st.touch_activity();
            st.play_notification_sound(false, true);
        });
    }

    {
        let st = state.clone();
        store.on_test_call_ringtone(move || {
            st.touch_activity();
            st.play_notification_sound(true, true);
        });
    }

    {
        let st = state.clone();
        store.on_test_sms_popup(move || {
            st.touch_activity();
            let label = st
                .active_modem()
                .map(|m| m.label)
                .unwrap_or_else(|| "Huawei E173".into());
            st.show_popup(
                "sms",
                "Новое SMS (+CMTI)",
                "MTS",
                "Баланс: 450.00 руб. Проверка всплывающего уведомления поверх всех окон.",
                &label,
            );
        });
    }

    {
        let st = state.clone();
        store.on_test_call_popup(move || {
            st.touch_activity();
            let label = st
                .active_modem()
                .map(|m| m.label)
                .unwrap_or_else(|| "Huawei E173".into());
            st.show_popup(
                "call",
                "Входящий звонок (+CLIP)",
                "+7 (918) 555-01-92",
                "Нажмите «Принять» для запуска аудиомоста 8 кГц PCM или «Сбросить».",
                &label,
            );
        });
    }

    // ---- 12. Dynamic Workspace Builder (Presets + Delete + Single-Column + 4-Way Move) ----
    {
        let st = state.clone();
        store.on_select_builder_preset(move |name| {
            st.touch_activity();
            let found = st.settings.lock().ok().and_then(|s| {
                s.builder_presets
                    .iter()
                    .find(|p| p.name == name.as_str())
                    .map(|p| p.modules.clone())
            });
            if let Some(mods) = found {
                if let Ok(mut items) = st.builder_items.lock() {
                    *items = merge_builder_with_defaults(&mods);
                }
                if let Ok(mut p) = st.builder_active_preset.lock() {
                    *p = name.to_string();
                }
                let msg = format!("Загружен пресет «{name}»");
                st.for_each_store(|s| s.set_builder_status(msg.clone().into()));
                st.refresh_builder_all();
            }
        });
    }

    {
        let st = state.clone();
        store.on_save_builder_preset(move |name| {
            st.touch_activity();
            let preset_name = if name.trim().is_empty() {
                format!("Пресет {}", Local::now().format("%H:%M"))
            } else {
                name.trim().to_string()
            };
            let current = st.builder_items.lock().map(|g| g.clone()).unwrap_or_default();
            if let Ok(mut s) = st.settings.lock() {
                if let Some(existing) = s.builder_presets.iter_mut().find(|p| p.name == preset_name)
                {
                    existing.modules = current;
                } else {
                    s.builder_presets.push(BuilderPresetConfig {
                        name: preset_name.clone(),
                        modules: current,
                    });
                }
            }
            if let Ok(mut p) = st.builder_active_preset.lock() {
                *p = preset_name.clone();
            }
            let _ = st.save_settings_now();
            let msg = format!("Пресет «{preset_name}» сохранён в settings.json");
            st.for_each_store(|s| s.set_builder_status(msg.clone().into()));
            st.apply_settings_all();
            st.refresh_builder_all();
        });
    }

    {
        let st = state.clone();
        store.on_delete_builder_preset(move |name| {
            st.touch_activity();
            let target = name.trim().to_string();
            let mut next_preset: Option<(String, Vec<crate::core::storage::BuilderModuleConfig>)> =
                None;
            let mut deleted = false;
            if let Ok(mut s) = st.settings.lock() {
                if s.builder_presets.len() > 1 {
                    let before = s.builder_presets.len();
                    s.builder_presets.retain(|p| p.name != target);
                    if s.builder_presets.len() < before {
                        deleted = true;
                        if let Some(first) = s.builder_presets.first() {
                            next_preset = Some((first.name.clone(), first.modules.clone()));
                        }
                    }
                }
            }
            if deleted {
                if let Some((next_name, mods)) = next_preset {
                    if let Ok(mut items) = st.builder_items.lock() {
                        *items = merge_builder_with_defaults(&mods);
                    }
                    if let Ok(mut p) = st.builder_active_preset.lock() {
                        *p = next_name;
                    }
                }
                let _ = st.save_settings_now();
                let msg = format!("Пресет «{target}» удалён");
                st.for_each_store(|s| s.set_builder_status(msg.clone().into()));
                st.apply_settings_all();
                st.refresh_builder_all();
            } else {
                st.for_each_store(|s| {
                    s.set_builder_status("Нельзя удалить единственный оставшийся пресет".into())
                });
            }
        });
    }

    {
        let st = state.clone();
        store.on_set_builder_single_column(move |single| {
            let prev = st.builder_single_column.swap(single, Ordering::Relaxed);
            if prev != single {
                st.refresh_builder_all();
            }
        });
    }

    {
        let st = state.clone();
        store.on_toggle_builder_item(move |idx| {
            st.touch_activity();
            if let Ok(mut items) = st.builder_items.lock() {
                if let Some(it) = items.get_mut(idx as usize) {
                    it.enabled = !it.enabled;
                }
            }
            st.refresh_builder_all();
        });
    }

    {
        let st = state.clone();
        store.on_cycle_builder_span(move |idx| {
            st.touch_activity();
            if let Ok(mut items) = st.builder_items.lock() {
                if let Some(it) = items.get_mut(idx as usize) {
                    it.span = match it.span {
                        1 => 2,
                        2 => 3,
                        _ => 1,
                    };
                }
            }
            st.refresh_builder_all();
        });
    }

    {
        let st = state.clone();
        store.on_move_builder_item(move |idx, delta| {
            st.touch_activity();
            if let Ok(mut items) = st.builder_items.lock() {
                let i = idx as isize;
                let target = i + delta as isize;
                if i >= 0
                    && target >= 0
                    && (i as usize) < items.len()
                    && (target as usize) < items.len()
                {
                    items.swap(i as usize, target as usize);
                }
            }
            st.refresh_builder_all();
        });
    }

    // ---- Freeform Mini-Window Callbacks (16px Snap, Resize, Focus, Min, Close, Auto-Tile) ----
    {
        let st = state.clone();
        store.on_move_builder_window(move |id, raw_x, raw_y| {
            st.touch_activity();
            let snap = |v: i32| ((v + 8) / 16) * 16;
            if let Ok(mut items) = st.builder_items.lock() {
                let top_z = items.iter().map(|m| m.z_order).max().unwrap_or(0) + 1;
                if let Some(it) = items.iter_mut().find(|m| m.id == id.as_str()) {
                    it.x = snap(raw_x).max(8);
                    it.y = snap(raw_y).max(8);
                    it.z_order = top_z;
                }
            }
            st.refresh_builder_all();
        });
    }

    {
        let st = state.clone();
        store.on_resize_builder_window(move |id, raw_w, raw_h| {
            st.touch_activity();
            let snap = |v: i32| ((v + 8) / 16) * 16;
            if let Ok(mut items) = st.builder_items.lock() {
                let top_z = items.iter().map(|m| m.z_order).max().unwrap_or(0) + 1;
                if let Some(it) = items.iter_mut().find(|m| m.id == id.as_str()) {
                    it.width = snap(raw_w).clamp(320, 2200);
                    it.height = snap(raw_h).clamp(240, 1400);
                    it.z_order = top_z;
                }
            }
            st.refresh_builder_all();
        });
    }

    {
        let st = state.clone();
        store.on_focus_builder_window(move |id| {
            st.touch_activity();
            let mut changed = false;
            if let Ok(mut items) = st.builder_items.lock() {
                let max_z = items.iter().map(|m| m.z_order).max().unwrap_or(0);
                let tie_at_top = items.iter().filter(|m| m.z_order == max_z).count() > 1;
                if let Some(it) = items.iter_mut().find(|m| m.id == id.as_str()) {
                    if it.z_order < max_z || tie_at_top {
                        it.z_order = max_z + 1;
                        changed = true;
                    }
                }
            }
            if changed {
                st.refresh_builder_all();
            }
        });
    }

    {
        let st = state.clone();
        store.on_toggle_builder_window_min(move |id| {
            st.touch_activity();
            if let Ok(mut items) = st.builder_items.lock() {
                let top_z = items.iter().map(|m| m.z_order).max().unwrap_or(0) + 1;
                if let Some(it) = items.iter_mut().find(|m| m.id == id.as_str()) {
                    it.minimized = !it.minimized;
                    it.z_order = top_z;
                }
            }
            st.refresh_builder_all();
        });
    }

    {
        let st = state.clone();
        store.on_close_builder_window(move |id| {
            st.touch_activity();
            if let Ok(mut items) = st.builder_items.lock() {
                if let Some(it) = items.iter_mut().find(|m| m.id == id.as_str()) {
                    it.enabled = false;
                }
            }
            st.refresh_builder_all();
        });
    }

    {
        let st = state.clone();
        store.on_auto_tile_builder(move || {
            st.touch_activity();
            if let Ok(mut items) = st.builder_items.lock() {
                auto_tile_builder_items(&mut items);
            }
            st.for_each_store(|s| {
                s.set_builder_status("Мини-окна выровнены по сетке 2×N".into());
            });
            st.refresh_builder_all();
        });
    }
}
