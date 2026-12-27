use crate::core::scenarios::ScenarioRunResult;
use anyhow::Result;
use chrono::Local;
use rust_xlsxwriter::{Color, Format, Workbook};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExcelColumnConfig {
    pub key: String,
    pub header: String,
    pub enabled: bool,
}

pub fn default_columns() -> Vec<ExcelColumnConfig> {
    vec![
        ExcelColumnConfig { key: "timestamp".into(), header: "Время".into(), enabled: true },
        ExcelColumnConfig { key: "modem_label".into(), header: "Модем".into(), enabled: true },
        ExcelColumnConfig { key: "imei".into(), header: "IMEI".into(), enabled: true },
        ExcelColumnConfig { key: "imsi".into(), header: "IMSI".into(), enabled: true },
        ExcelColumnConfig { key: "own_number".into(), header: "Номер".into(), enabled: true },
        ExcelColumnConfig { key: "balance_start".into(), header: "Баланс ДО".into(), enabled: true },
        ExcelColumnConfig { key: "balance_end".into(), header: "Баланс ПОСЛЕ".into(), enabled: true },
        ExcelColumnConfig { key: "balance_diff".into(), header: "Разница".into(), enabled: true },
        ExcelColumnConfig { key: "balance_status".into(), header: "Сверка".into(), enabled: true },
    ]
}

/// Writes `UserData/Excel/scenario_results.xlsx`. If locked by Microsoft Excel, writes a timestamped fallback copy.
pub fn export_results(
    target_path: &Path,
    columns: &[ExcelColumnConfig],
    rows: &[ScenarioRunResult],
) -> Result<PathBuf> {
    let mut wb = Workbook::new();
    let sheet = wb.add_worksheet();
    sheet.set_name("Результаты")?;

    let header_fmt = Format::new().set_bold();
    let ok_fmt = Format::new().set_font_color(Color::Green).set_bold();
    let fail_fmt = Format::new().set_font_color(Color::Red).set_bold();
    let warn_fmt = Format::new().set_font_color(Color::RGB(0xD97706)).set_bold();

    let active_cols: Vec<&ExcelColumnConfig> = columns.iter().filter(|c| c.enabled).collect();
    for (col_idx, col) in active_cols.iter().enumerate() {
        sheet.write_string_with_format(0, col_idx as u16, &col.header, &header_fmt)?;
    }

    for (row_idx, item) in rows.iter().enumerate() {
        let r = (row_idx + 1) as u32;
        for (col_idx, col) in active_cols.iter().enumerate() {
            let c = col_idx as u16;
            match col.key.as_str() {
                "timestamp" => { sheet.write_string(r, c, &item.timestamp)?; }
                "modem_label" => { sheet.write_string(r, c, &item.modem_label)?; }
                "imei" => { sheet.write_string(r, c, &item.imei)?; }
                "imsi" => { sheet.write_string(r, c, &item.imsi)?; }
                "own_number" => { sheet.write_string(r, c, &item.own_number)?; }
                "balance_start" => { sheet.write_number(r, c, item.balance_start)?; }
                "balance_end" => { sheet.write_number(r, c, item.balance_end)?; }
                "balance_diff" => { sheet.write_number(r, c, item.balance_diff)?; }
                "balance_status" => {
                    let st = item.resolved_status();
                    let fmt = match st.as_str() {
                        "СОВПАЛ" => &ok_fmt,
                        "НЕ СОВПАЛ" => &fail_fmt,
                        _ => &warn_fmt,
                    };
                    sheet.write_string_with_format(r, c, &st, fmt)?;
                }
                _ => {}
            }
        }
    }

    match wb.save(target_path) {
        Ok(()) => Ok(target_path.to_path_buf()),
        Err(_) => {
            let stamp = Local::now().format("%Y%m%d_%H%M%S");
            let fallback = target_path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(format!("scenario_results_{stamp}.xlsx"));
            wb.save(&fallback)?;
            Ok(fallback)
        }
    }
}
