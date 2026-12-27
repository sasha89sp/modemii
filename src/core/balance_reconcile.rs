use crate::core::db::{Database, PendingBalanceJob, SmsRecord};
use crate::core::scenario_parsers::extract_balance_from_sms;
use crate::core::scenarios::ScenarioRunResult;
use chrono::{Local, NaiveDateTime, TimeZone};

#[derive(Debug, Clone)]
pub struct ReconcileOutcome {
    pub run_id: i64,
    pub modem_label: String,
    pub scenario_name: String,
    pub balance_start: f64,
    pub balance_end: f64,
    pub balance_diff: f64,
    pub status: String,
    pub expired: bool,
    pub detail: String,
}

fn effective_sms_epoch_ms(sms: &SmsRecord) -> i64 {
    if let Ok(naive) = NaiveDateTime::parse_from_str(sms.timestamp.trim(), "%Y-%m-%d %H:%M:%S") {
        if let Some(local_dt) = Local.from_local_datetime(&naive).earliest() {
            return local_dt.timestamp_millis();
        }
    }
    sms.received_epoch_ms
}

/// Matches delayed incoming balance SMS against pending scenario checkpoints chronologically:
/// SMS SCTS timestamps have 1-second precision, so we floor comparison by 1000ms.
/// SMS arriving before `after_req_ms` (and after `before_req_ms`) always belong to BEFORE;
/// SMS arriving at/after `after_req_ms` fill any still-missing BEFORE slot first (if >=2 arrived
/// and BEFORE was missing) or fill AFTER cleanly without cross-contaminating a single reading.
pub fn reconcile_pending_balance_runs(db: &Database, now_ms: i64) -> Vec<ReconcileOutcome> {
    let jobs = match db.list_pending_balance_jobs() {
        Ok(list) => list,
        Err(e) => {
            db.log_system(
                "WARN",
                "Сценарии",
                &format!("DIAG: ошибка чтения scenario_balance_pending: {e:#}"),
            );
            return Vec::new();
        }
    };

    let mut outcomes = Vec::new();
    for job in jobs {
        if let Some(out) = reconcile_single_job(db, &job, now_ms) {
            outcomes.push(out);
        }
    }
    outcomes
}

fn reconcile_single_job(
    db: &Database,
    job: &PendingBalanceJob,
    now_ms: i64,
) -> Option<ReconcileOutcome> {
    let mut before_val = job.before_val;
    let mut after_val = job.after_val;
    let mut before_sms_id = job.before_sms_id;
    let mut after_sms_id = job.after_sms_id;

    let still_need_before = job.need_before && before_val.is_none();
    let still_need_after = job.need_after && after_val.is_none();

    if still_need_before || still_need_after {
        let filter_lc = job.sender_filter.trim().to_lowercase();
        let sms_rows = match db.list_inbox_sms_after_id(job.baseline_sms_id, &job.imei) {
            Ok(rows) => rows,
            Err(e) => {
                db.log_system(
                    "WARN",
                    &job.modem_label,
                    &format!("DIAG: не удалось загрузить SMS для дозаполнения run_id={}: {e:#}", job.run_id),
                );
                Vec::new()
            }
        };

        let mut candidates: Vec<(i64, i64, f64, String, String)> = Vec::new();
        for sms in sms_rows {
            if Some(sms.id) == before_sms_id || Some(sms.id) == after_sms_id {
                continue;
            }
            if !filter_lc.is_empty() && !sms.sender.to_lowercase().contains(&filter_lc) {
                continue;
            }
            if let Some(val) = extract_balance_from_sms(&sms.body) {
                let eff_ms = effective_sms_epoch_ms(&sms);
                candidates.push((eff_ms, sms.id, val, sms.sender, sms.timestamp));
            }
        }
        // Chronological ascending order by effective timestamp (SCTS / receive epoch), tie-broken by DB id.
        candidates.sort_by_key(|c| (c.0, c.1));

        // 1) Assign strictly pre-AFTER SMS to missing BEFORE slot (tolerance -1500ms for 1s SCTS floor).
        let before_floor_ms = job.before_req_ms.saturating_sub(1500);
        let after_floor_ms = job.after_req_ms.saturating_sub(1000);

        let mut used_ids: Vec<i64> = Vec::new();
        if still_need_before && before_val.is_none() {
            let pre_after: Vec<_> = candidates
                .iter()
                .filter(|c| c.0 >= before_floor_ms && c.0 < after_floor_ms)
                .collect();
            if let Some(c) = pre_after.first() {
                before_val = Some(c.2);
                before_sms_id = Some(c.1);
                used_ids.push(c.1);
            }
        }

        // 2) Assign post-AFTER SMS.
        let post_after: Vec<_> = candidates
            .iter()
            .filter(|c| !used_ids.contains(&c.1) && c.0 >= after_floor_ms)
            .collect();

        if still_need_before && before_val.is_none() {
            // If BEFORE SMS was delayed past AFTER USSD and >=2 balance SMS exist chronologically,
            // earliest goes to BEFORE and latest goes to AFTER. Never copy a single SMS into both.
            if post_after.len() >= 2 && still_need_after && after_val.is_none() {
                let first = post_after[0];
                let last = post_after[post_after.len() - 1];
                before_val = Some(first.2);
                before_sms_id = Some(first.1);
                after_val = Some(last.2);
                after_sms_id = Some(last.1);
            } else if !still_need_after && post_after.len() == 1 {
                // Edge case: AFTER was already retrieved via USSD, and BEFORE arrived slightly late.
                let only = post_after[0];
                before_val = Some(only.2);
                before_sms_id = Some(only.1);
            }
        } else if still_need_after && after_val.is_none() {
            if let Some(last) = post_after.last() {
                after_val = Some(last.2);
                after_sms_id = Some(last.1);
            }
        }
    }

    let resolved_before = !job.need_before || before_val.is_some();
    let resolved_after = !job.need_after || after_val.is_some();

    if resolved_before && resolved_after {
        let b_v = before_val.unwrap_or(0.0);
        let e_v = after_val.unwrap_or(b_v);
        let (diff, matched) = ScenarioRunResult::evaluate_balance(b_v, e_v);
        let status = if matched { "СОВПАЛ" } else { "НЕ СОВПАЛ" };
        if let Err(e) = db.finalize_pending_balance_run(job.run_id, b_v, e_v, diff, status) {
            db.log_system(
                "WARN",
                &job.modem_label,
                &format!("DIAG: не удалось финализировать баланс run_id={}: {e:#}", job.run_id),
            );
            return None;
        }
        let detail = format!(
            "Баланс дозаполнен по SMS (run_id={}, before_sms={:?}, after_sms={:?}): {:.2} -> {:.2} ({:+.2} ₽, {})",
            job.run_id, before_sms_id, after_sms_id, b_v, e_v, diff, status
        );
        db.log_operation(&job.modem_label, &format!("Дозаполнение SMS: {}", job.scenario_name), status);
        return Some(ReconcileOutcome {
            run_id: job.run_id,
            modem_label: job.modem_label.clone(),
            scenario_name: job.scenario_name.clone(),
            balance_start: b_v,
            balance_end: e_v,
            balance_diff: diff,
            status: status.to_string(),
            expired: false,
            detail,
        });
    }

    // Persist partial progress (e.g., BEFORE received while waiting for AFTER).
    if before_val != job.before_val
        || after_val != job.after_val
        || before_sms_id != job.before_sms_id
        || after_sms_id != job.after_sms_id
    {
        let _ = db.update_pending_balance_progress(
            job.run_id,
            before_val,
            after_val,
            before_sms_id,
            after_sms_id,
        );
    }

    // Timeout expiration -> mark "НЕТ ДАННЫХ" instead of false "СОВПАЛ".
    if now_ms >= job.expires_at_ms {
        let b_v = before_val.unwrap_or(0.0);
        let e_v = after_val.unwrap_or(0.0);
        let diff = if before_val.is_some() && after_val.is_some() {
            ((e_v - b_v) * 100.0).round() / 100.0
        } else {
            0.0
        };
        let status = "НЕТ ДАННЫХ";
        if let Err(e) = db.finalize_pending_balance_run(job.run_id, b_v, e_v, diff, status) {
            db.log_system(
                "WARN",
                &job.modem_label,
                &format!("DIAG: ошибка закрытия истёкшей задачи run_id={}: {e:#}", job.run_id),
            );
            return None;
        }
        let detail = format!(
            "Таймаут ожидания SMS о балансе (run_id={}, ДО={:?}, ПОСЛЕ={:?}) -> {}",
            job.run_id, before_val, after_val, status
        );
        db.log_operation(&job.modem_label, &format!("Дозаполнение SMS: {}", job.scenario_name), status);
        return Some(ReconcileOutcome {
            run_id: job.run_id,
            modem_label: job.modem_label.clone(),
            scenario_name: job.scenario_name.clone(),
            balance_start: b_v,
            balance_end: e_v,
            balance_diff: diff,
            status: status.to_string(),
            expired: true,
            detail,
        });
    }

    None
}
