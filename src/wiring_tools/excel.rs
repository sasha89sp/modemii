use crate::app_state::AppRuntime;
use crate::core::excel::{default_columns, export_results};
use crate::core::storage::{default_excel_presets, ExcelPresetConfig};
use crate::AppStore;

pub fn wire_excel(store: &AppStore<'_>, state: &AppRuntime) {
    // ---- 6b. Excel Column Builder, Presets & Export ----
    {
        let st = state.clone();
        store.on_rebuild_excel(move || {
            st.touch_activity();
            let cols = st
                .settings
                .lock()
                .map(|s| s.excel_columns.clone())
                .unwrap_or_default();
            let rows = st.db.list_scenario_runs().unwrap_or_default();
            let msg = match export_results(&st.storage.excel_path(), &cols, &rows) {
                Ok(p) => format!("Excel пересобран: {} ({} строк)", p.display(), rows.len()),
                Err(e) => format!("Ошибка Excel: {e}"),
            };
            st.for_each_store(|s| s.set_scenario_last_info(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_toggle_excel_col(move |idx| {
            st.touch_activity();
            if let Ok(mut s) = st.settings.lock() {
                if let Some(col) = s.excel_columns.get_mut(idx as usize) {
                    col.enabled = !col.enabled;
                }
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_move_excel_col(move |idx, delta| {
            st.touch_activity();
            if let Ok(mut s) = st.settings.lock() {
                let i = idx as isize;
                let target = i + delta as isize;
                if i >= 0
                    && target >= 0
                    && (i as usize) < s.excel_columns.len()
                    && (target as usize) < s.excel_columns.len()
                {
                    s.excel_columns.swap(i as usize, target as usize);
                }
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_rename_excel_col(move |idx, new_header| {
            st.touch_activity();
            let h = new_header.trim().to_string();
            if h.is_empty() {
                return;
            }
            if let Ok(mut s) = st.settings.lock() {
                if let Some(col) = s.excel_columns.get_mut(idx as usize) {
                    col.header = h;
                }
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| s.set_scenario_last_info("Заголовок колонки Excel обновлён".into()));
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_reset_excel_cols(move || {
            st.touch_activity();
            if let Ok(mut s) = st.settings.lock() {
                s.excel_columns = default_columns();
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| {
                s.set_active_excel_preset("Полный".into());
                s.set_scenario_last_info("Колонки Excel сброшены по умолчанию".into());
            });
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_select_excel_preset(move |name| {
            st.touch_activity();
            let target = name.trim().to_string();
            let mut applied = false;
            if let Ok(mut s) = st.settings.lock() {
                if let Some(p) = s.excel_presets.iter().find(|p| p.name == target).cloned() {
                    s.excel_columns = p.columns;
                    applied = true;
                }
            }
            if applied {
                let _ = st.save_settings_now();
                st.for_each_store(|s| {
                    s.set_active_excel_preset(target.clone().into());
                    s.set_scenario_last_info(
                        format!("Применён пресет колонок Excel: {target}").into(),
                    );
                });
                st.apply_settings_all();
            }
        });
    }

    {
        let st = state.clone();
        store.on_save_excel_preset(move |name| {
            st.touch_activity();
            let n = name.trim().to_string();
            if n.is_empty() {
                return;
            }
            if let Ok(mut s) = st.settings.lock() {
                let cols = s.excel_columns.clone();
                if let Some(existing) = s.excel_presets.iter_mut().find(|p| p.name == n) {
                    existing.columns = cols;
                } else {
                    s.excel_presets.push(ExcelPresetConfig {
                        name: n.clone(),
                        columns: cols,
                    });
                }
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| {
                s.set_active_excel_preset(n.clone().into());
                s.set_scenario_last_info(format!("Пресет колонок Excel «{n}» сохранён").into());
            });
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_delete_excel_preset(move |name| {
            st.touch_activity();
            let target = name.trim().to_string();
            let mut next_active = String::from("Полный");
            if let Ok(mut s) = st.settings.lock() {
                s.excel_presets.retain(|p| p.name != target);
                if s.excel_presets.is_empty() {
                    s.excel_presets = default_excel_presets();
                }
                if let Some(first) = s.excel_presets.first() {
                    next_active = first.name.clone();
                }
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| {
                s.set_active_excel_preset(next_active.clone().into());
                s.set_scenario_last_info(format!("Пресет колонок Excel «{target}» удалён").into());
            });
            st.apply_settings_all();
        });
    }
}
