use crate::core::scenarios::ScenarioRunResult;
use anyhow::Result;
use chrono::Local;
use rusqlite::{params, Connection};
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub struct SmsRecord {
    pub id: i64,
    pub modem_imei: String,
    pub folder: String,
    pub sender: String,
    pub body: String,
    pub timestamp: String,
    pub unread: bool,
    pub pdu_hash: String,
    pub received_epoch_ms: i64,
}

#[derive(Debug, Clone)]
pub struct PendingBalanceJob {
    pub run_id: i64,
    pub imei: String,
    pub modem_label: String,
    pub scenario_name: String,
    pub before_req_ms: i64,
    pub after_req_ms: i64,
    pub before_val: Option<f64>,
    pub after_val: Option<f64>,
    pub need_before: bool,
    pub need_after: bool,
    pub baseline_sms_id: i64,
    pub sender_filter: String,
    pub before_sms_id: Option<i64>,
    pub after_sms_id: Option<i64>,
    pub expires_at_ms: i64,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct CallHistoryRecord {
    pub id: i64,
    pub modem_imei: String,
    pub modem_label: String,
    pub number: String,
    pub contact_name: String,
    pub direction: String,
    pub duration_sec: u32,
    pub timestamp: String,
}

#[derive(Debug, Clone)]
pub struct ContactRecord {
    pub id: i64,
    pub name: String,
    pub number: String,
    pub storage: String,
    pub sim_index: Option<u32>,
    pub work_phone: String,
    pub home_phone: String,
    pub email: String,
    pub notes: String,
}

#[derive(Debug, Clone)]
pub struct LogRecord {
    pub id: i64,
    pub timestamp: String,
    pub level: String,
    pub modem_label: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct UssdHistoryRecord {
    pub id: i64,
    pub ts: String,
    pub modem_imei: String,
    pub modem_label: String,
    pub port: String,
    pub cmd: String,
    pub dcs: String,
    pub resp: String,
    pub raw_trace: String,
}

#[derive(Debug, Clone)]
pub struct AtHistoryRecord {
    pub id: i64,
    pub ts: String,
    pub modem_imei: String,
    pub port: String,
    pub cmd: String,
    pub response: String,
    pub is_error: bool,
}

pub struct Database {
    conn: Mutex<Connection>,
    read_only: bool,
}

impl Database {
    pub fn open_and_migrate(path: &Path) -> Result<Self> {
        let (db, _) = Self::open_checked(path, false)?;
        Ok(db)
    }

    /// Opens SQLite with transactional `PRAGMA user_version` migrations and downgrade/read-only protection.
    pub fn open_checked(path: &Path, force_read_only: bool) -> Result<(Self, Option<String>)> {
        let (conn, ro, warning) =
            crate::core::db_migrations::open_and_migrate_connection(path, force_read_only)?;
        Ok((
            Self {
                conn: Mutex::new(conn),
                read_only: ro,
            },
            warning,
        ))
    }

    pub fn is_read_only(&self) -> bool { self.read_only }
    fn lock_conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn schema_user_version(&self) -> i32 {
        self.conn
            .lock()
            .ok()
            .and_then(|c| c.query_row("PRAGMA user_version;", [], |r| r.get(0)).ok())
            .unwrap_or(0)
    }

    /// Flushes and truncates the WAL journal cleanly on application exit.
    pub fn checkpoint_truncate(&self) {
        if self.read_only {
            return;
        }
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        }
    }

    /// Creates a consistent standalone snapshot via `VACUUM INTO` (safe for backups and WebDAV sync).
    pub fn snapshot_to(&self, dest: &Path) -> Result<()> {
        let conn = self.lock_conn();
        crate::core::db_migrations::vacuum_into_snapshot(&conn, dest)
    }

    // ---- SMS + Tombstones ----
    pub fn insert_sms_if_new(
        &self,
        modem_imei: &str,
        folder: &str,
        sender: &str,
        body: &str,
        timestamp: &str,
        unread: bool,
        pdu_hash: &str,
    ) -> Result<bool> {
        let conn = self.lock_conn();
        let tomb: i64 = conn.query_row(
            "SELECT COUNT(1) FROM sms_tombstones WHERE pdu_hash = ?1",
            params![pdu_hash],
            |r| r.get(0),
        )?;
        if tomb > 0 {
            return Ok(false);
        }
        let now_ms = Local::now().timestamp_millis();
        let changed = conn.execute(
            "INSERT OR IGNORE INTO sms_messages(modem_imei, folder, sender, body, timestamp, unread, pdu_hash, received_epoch_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![modem_imei, folder, sender, body, timestamp, unread as i32, pdu_hash, now_ms],
        )?;
        Ok(changed > 0)
    }

    pub fn list_sms(&self, folder: &str) -> Result<Vec<SmsRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, modem_imei, folder, sender, body, timestamp, unread, COALESCE(pdu_hash, ''), COALESCE(received_epoch_ms, 0)
             FROM sms_messages WHERE folder = ?1 ORDER BY id DESC LIMIT 1000",
        )?;
        let rows = stmt
            .query_map(params![folder], |r| {
                Ok(SmsRecord {
                    id: r.get(0)?,
                    modem_imei: r.get(1)?,
                    folder: r.get(2)?,
                    sender: r.get(3)?,
                    body: r.get(4)?,
                    timestamp: r.get(5)?,
                    unread: r.get::<_, i32>(6)? != 0,
                    pdu_hash: r.get(7)?,
                    received_epoch_ms: r.get(8)?,
                })
            })?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    }

    pub fn latest_inbox_sms_id(&self) -> i64 {
        let conn = self.lock_conn();
        conn.query_row(
            "SELECT COALESCE(MAX(id), 0) FROM sms_messages WHERE folder = 'inbox'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0)
    }

    pub fn list_inbox_sms_after_id(&self, min_id: i64, imei: &str) -> Result<Vec<SmsRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, modem_imei, folder, sender, body, timestamp, unread, COALESCE(pdu_hash, ''), COALESCE(received_epoch_ms, 0)
             FROM sms_messages
             WHERE folder = 'inbox' AND id > ?1 AND (?2 = '' OR modem_imei = ?2)
             ORDER BY id ASC LIMIT 200",
        )?;
        let rows = stmt
            .query_map(params![min_id, imei], |r| {
                Ok(SmsRecord {
                    id: r.get(0)?,
                    modem_imei: r.get(1)?,
                    folder: r.get(2)?,
                    sender: r.get(3)?,
                    body: r.get(4)?,
                    timestamp: r.get(5)?,
                    unread: r.get::<_, i32>(6)? != 0,
                    pdu_hash: r.get(7)?,
                    received_epoch_ms: r.get(8)?,
                })
            })?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    }

    pub fn move_sms_folder(&self, id: i64, folder: &str) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute("UPDATE sms_messages SET folder = ?1 WHERE id = ?2", params![folder, id])?;
        Ok(())
    }

    pub fn insert_draft_sms(
        &self,
        modem_imei: &str,
        sender: &str,
        body: &str,
    ) -> Result<i64> {
        let conn = self.lock_conn();
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let draft_key = format!("draft_{}", Local::now().timestamp_millis());
        conn.execute(
            "INSERT INTO sms_messages(modem_imei, folder, sender, body, timestamp, unread, pdu_hash)
             VALUES (?1, 'drafts', ?2, ?3, ?4, 0, ?5)",
            params![modem_imei, sender, body, ts, draft_key],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn delete_draft_sms(&self, id: i64) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM sms_messages WHERE id = ?1 AND folder = 'drafts'", params![id])?;
        Ok(())
    }

    pub fn mark_sms_read(&self, id: i64) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute("UPDATE sms_messages SET unread = 0 WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn permanently_delete_sms(&self, id: i64, pdu_hash: &str) -> Result<()> {
        let conn = self.lock_conn();
        if !pdu_hash.is_empty() {
            conn.execute(
                "INSERT OR IGNORE INTO sms_tombstones(pdu_hash, deleted_at) VALUES (?1, datetime('now'))",
                params![pdu_hash],
            )?;
        }
        conn.execute("DELETE FROM sms_messages WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn tombstone_count(&self) -> i64 {
        let conn = self.lock_conn();
        conn.query_row("SELECT COUNT(1) FROM sms_tombstones", [], |r| r.get(0))
            .unwrap_or(0)
    }

    pub fn unread_sms_count(&self) -> i64 {
        let conn = self.lock_conn();
        conn.query_row(
            "SELECT COUNT(1) FROM sms_messages WHERE folder = 'inbox' AND unread = 1",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0)
    }

    pub fn count_sms_all(&self) -> usize {
        let conn = self.lock_conn();
        conn.query_row("SELECT COUNT(1) FROM sms_messages", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0)
            .max(0) as usize
    }

    pub fn count_calls(&self) -> usize {
        let conn = self.lock_conn();
        conn.query_row("SELECT COUNT(1) FROM call_history", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0)
            .max(0) as usize
    }

    pub fn count_contacts(&self) -> usize {
        let conn = self.lock_conn();
        conn.query_row("SELECT COUNT(1) FROM contacts", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0)
            .max(0) as usize
    }

    pub fn count_scenario_runs(&self) -> usize {
        let conn = self.lock_conn();
        conn.query_row("SELECT COUNT(1) FROM scenario_runs", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0)
            .max(0) as usize
    }

    // ---- IMSI Own Number Cache ----
    pub fn get_cached_own_number(&self, imsi: &str) -> Option<String> {
        let key = imsi.trim();
        if key.is_empty() || key == "—" {
            return None;
        }
        let conn = self.lock_conn();
        conn.query_row(
            "SELECT phone_number FROM imsi_number_cache WHERE imsi = ?1",
            params![key],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .filter(|s| !s.trim().is_empty())
    }

    pub fn set_cached_own_number(&self, imsi: &str, phone_number: &str) {
        let key = imsi.trim();
        let num = phone_number.trim();
        if key.is_empty() || key == "—" || num.is_empty() || num == "—" {
            return;
        }
        let conn = self.lock_conn();
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let _ = conn.execute(
            "INSERT INTO imsi_number_cache(imsi, phone_number, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(imsi) DO UPDATE SET phone_number = excluded.phone_number, updated_at = excluded.updated_at",
            params![key, num, ts],
        );
        // Automatically backfill any previous scenario runs with empty/missing own_number for this IMSI.
        let _ = conn.execute(
            "UPDATE scenario_runs SET own_number = ?1 WHERE imsi = ?2 AND (own_number IS NULL OR own_number = '' OR own_number = '—')",
            params![num, key],
        );
    }

    pub fn update_scenario_run_own_number(&self, run_id: i64, own_number: &str) -> Result<()> {
        let num = own_number.trim();
        if run_id <= 0 || num.is_empty() || num == "—" {
            return Ok(());
        }
        let conn = self.lock_conn();
        conn.execute(
            "UPDATE scenario_runs SET own_number = ?1 WHERE id = ?2 AND (own_number IS NULL OR own_number = '' OR own_number = '—')",
            params![num, run_id],
        )?;
        Ok(())
    }

    // ---- Call History ----
    pub fn insert_call(
        &self,
        modem_imei: &str,
        modem_label: &str,
        number: &str,
        direction: &str,
        duration_sec: u32,
    ) -> Result<()> {
        let contact = self.lookup_contact_name(number).unwrap_or_default();
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO call_history(modem_imei, modem_label, number, contact_name, direction, duration_sec, timestamp)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![modem_imei, modem_label, number, contact, direction, duration_sec, ts],
        )?;
        Ok(())
    }

    pub fn list_calls(&self) -> Result<Vec<CallHistoryRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, COALESCE(modem_imei, ''), modem_label, number, COALESCE(contact_name, ''), direction, duration_sec, timestamp
             FROM call_history ORDER BY id DESC LIMIT 1000",
        )?;
        let mapped = stmt.query_map([], |r| {
            Ok(CallHistoryRecord {
                id: r.get(0)?,
                modem_imei: r.get(1)?,
                modem_label: r.get(2)?,
                number: r.get(3)?,
                contact_name: r.get(4)?,
                direction: r.get(5)?,
                duration_sec: r.get(6)?,
                timestamp: r.get(7)?,
            })
        })?;
        Ok(mapped.filter_map(Result::ok).collect())
    }

    pub fn delete_call(&self, id: i64) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM call_history WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn update_latest_call_duration(&self, number: &str, duration_sec: u32) -> Result<()> {
        let conn = self.lock_conn();
        if number.trim().is_empty() {
            conn.execute(
                "UPDATE call_history SET duration_sec = ?1 WHERE id = (SELECT id FROM call_history ORDER BY id DESC LIMIT 1)",
                params![duration_sec],
            )?;
        } else {
            conn.execute(
                "UPDATE call_history SET duration_sec = ?1 WHERE id = (SELECT id FROM call_history WHERE number = ?2 ORDER BY id DESC LIMIT 1)",
                params![duration_sec, number.trim()],
            )?;
        }
        Ok(())
    }

    pub fn clear_all_calls(&self) -> Result<usize> {
        let conn = self.lock_conn();
        let n = conn.execute("DELETE FROM call_history", [])?;
        Ok(n)
    }

    // ---- Contacts ----
    pub fn upsert_contact(&self, name: &str, number: &str, storage: &str) -> Result<()> {
        self.upsert_contact_full(name, number, storage, None)
    }

    pub fn upsert_contact_full(
        &self,
        name: &str,
        number: &str,
        storage: &str,
        sim_index: Option<u32>,
    ) -> Result<()> {
        let conn = self.lock_conn();
        if let Some(idx) = sim_index {
            let updated = conn.execute(
                "UPDATE contacts SET name = ?1, number = ?2 WHERE storage = 'SIM' AND sim_index = ?3",
                params![name, number, idx as i64],
            )?;
            if updated > 0 {
                return Ok(());
            }
        }
        let existing: i64 = conn
            .query_row(
                "SELECT COUNT(1) FROM contacts WHERE number = ?1 AND storage = ?2",
                params![number, storage],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if existing > 0 {
            conn.execute(
                "UPDATE contacts SET name = ?1, sim_index = COALESCE(?2, sim_index) WHERE number = ?3 AND storage = ?4",
                params![name, sim_index.map(|v| v as i64), number, storage],
            )?;
        } else {
            conn.execute(
                "INSERT INTO contacts(name, number, storage, sim_index) VALUES (?1, ?2, ?3, ?4)",
                params![name, number, storage, sim_index.map(|v| v as i64)],
            )?;
        }
        Ok(())
    }

    pub fn get_contact(&self, id: i64) -> Option<ContactRecord> {
        let conn = self.conn.lock().ok()?;
        conn.query_row(
            "SELECT id, name, number, storage, sim_index, COALESCE(work_phone,''), COALESCE(home_phone,''), COALESCE(email,''), COALESCE(notes,'') FROM contacts WHERE id = ?1",
            params![id],
            |r| {
                let idx: Option<i64> = r.get(4)?;
                Ok(ContactRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    number: r.get(2)?,
                    storage: r.get(3)?,
                    sim_index: idx.and_then(|v| if v > 0 { Some(v as u32) } else { None }),
                    work_phone: r.get(5)?,
                    home_phone: r.get(6)?,
                    email: r.get(7)?,
                    notes: r.get(8)?,
                })
            },
        )
        .ok()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_contact_extended(
        &self,
        id: i64,
        name: &str,
        number: &str,
        work_phone: &str,
        home_phone: &str,
        email: &str,
        notes: &str,
    ) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "UPDATE contacts SET name = ?1, number = ?2, work_phone = ?3, home_phone = ?4, email = ?5, notes = ?6 WHERE id = ?7",
            params![name, number, work_phone, home_phone, email, notes, id],
        )?;
        Ok(())
    }

    pub fn list_contacts(&self) -> Result<Vec<ContactRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, number, storage, sim_index, COALESCE(work_phone,''), COALESCE(home_phone,''), COALESCE(email,''), COALESCE(notes,'') FROM contacts ORDER BY name ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                let idx: Option<i64> = r.get(4)?;
                Ok(ContactRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    number: r.get(2)?,
                    storage: r.get(3)?,
                    sim_index: idx.and_then(|v| if v > 0 { Some(v as u32) } else { None }),
                    work_phone: r.get(5)?,
                    home_phone: r.get(6)?,
                    email: r.get(7)?,
                    notes: r.get(8)?,
                })
            })?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    }

    pub fn delete_contact(&self, id: i64) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM contacts WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn lookup_contact_name(&self, number: &str) -> Option<String> {
        let digits: String = number.chars().filter(|c| c.is_ascii_digit()).collect();
        let suffix = if digits.len() > 10 { &digits[digits.len() - 10..] } else { &digits };
        if suffix.is_empty() {
            return None;
        }
        let contacts = self.list_contacts().ok()?;
        contacts.into_iter().find_map(|c| {
            let cd: String = c.number.chars().filter(|ch| ch.is_ascii_digit()).collect();
            if cd.ends_with(suffix) { Some(c.name) } else { None }
        })
    }

    // ---- Scenarios & Pending Balance Reconciliation ----
    pub fn insert_scenario_run_returning_id(&self, r: &ScenarioRunResult) -> Result<i64> {
        let conn = self.lock_conn();
        let status = r.resolved_status();
        conn.execute(
            "INSERT INTO scenario_runs(timestamp, modem_label, imei, imsi, scenario_name, own_number, balance_start, balance_end, balance_diff, balance_status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                r.timestamp, r.modem_label, r.imei, r.imsi, r.scenario_name, r.own_number,
                r.balance_start, r.balance_end, r.balance_diff, status
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn insert_scenario_run(&self, r: &ScenarioRunResult) -> Result<()> {
        self.insert_scenario_run_returning_id(r).map(|_| ())
    }

    pub fn list_scenario_runs(&self) -> Result<Vec<ScenarioRunResult>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT timestamp, modem_label, imei, imsi, scenario_name, COALESCE(own_number,''),
                    COALESCE(balance_start,0), COALESCE(balance_end,0), COALESCE(balance_diff,0), balance_status
             FROM scenario_runs ORDER BY id DESC LIMIT 500",
        )?;
        let rows = stmt
            .query_map([], |r| {
                let status: String = r.get(9)?;
                Ok(ScenarioRunResult {
                    timestamp: r.get(0)?,
                    modem_label: r.get(1)?,
                    imei: r.get(2)?,
                    imsi: r.get(3)?,
                    scenario_name: r.get(4)?,
                    own_number: r.get(5)?,
                    balance_start: r.get(6)?,
                    balance_end: r.get(7)?,
                    balance_diff: r.get(8)?,
                    balance_matched: status == "СОВПАЛ",
                    balance_status: status,
                })
            })?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    }

    pub fn insert_pending_balance_job(&self, job: &PendingBalanceJob) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT OR REPLACE INTO scenario_balance_pending(
                run_id, imei, modem_label, scenario_name, before_req_ms, after_req_ms,
                before_val, after_val, need_before, need_after, baseline_sms_id, sender_filter,
                before_sms_id, after_sms_id, expires_at_ms, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![
                job.run_id,
                job.imei,
                job.modem_label,
                job.scenario_name,
                job.before_req_ms,
                job.after_req_ms,
                job.before_val,
                job.after_val,
                job.need_before as i32,
                job.need_after as i32,
                job.baseline_sms_id,
                job.sender_filter,
                job.before_sms_id,
                job.after_sms_id,
                job.expires_at_ms,
                job.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_pending_balance_jobs(&self) -> Result<Vec<PendingBalanceJob>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT run_id, imei, modem_label, scenario_name, before_req_ms, after_req_ms,
                    before_val, after_val, need_before, need_after, baseline_sms_id,
                    COALESCE(sender_filter, ''), before_sms_id, after_sms_id, expires_at_ms, created_at
             FROM scenario_balance_pending ORDER BY run_id ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(PendingBalanceJob {
                    run_id: r.get(0)?,
                    imei: r.get(1)?,
                    modem_label: r.get(2)?,
                    scenario_name: r.get(3)?,
                    before_req_ms: r.get(4)?,
                    after_req_ms: r.get(5)?,
                    before_val: r.get(6)?,
                    after_val: r.get(7)?,
                    need_before: r.get::<_, i32>(8)? != 0,
                    need_after: r.get::<_, i32>(9)? != 0,
                    baseline_sms_id: r.get(10)?,
                    sender_filter: r.get(11)?,
                    before_sms_id: r.get(12)?,
                    after_sms_id: r.get(13)?,
                    expires_at_ms: r.get(14)?,
                    created_at: r.get(15)?,
                })
            })?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    }

    pub fn update_pending_balance_progress(
        &self,
        run_id: i64,
        before_val: Option<f64>,
        after_val: Option<f64>,
        before_sms_id: Option<i64>,
        after_sms_id: Option<i64>,
    ) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "UPDATE scenario_balance_pending
             SET before_val = ?1, after_val = ?2, before_sms_id = ?3, after_sms_id = ?4
             WHERE run_id = ?5",
            params![before_val, after_val, before_sms_id, after_sms_id, run_id],
        )?;
        if let Some(bv) = before_val {
            conn.execute(
                "UPDATE scenario_runs SET balance_start = ?1 WHERE id = ?2",
                params![bv, run_id],
            )?;
        }
        if let Some(av) = after_val {
            conn.execute(
                "UPDATE scenario_runs SET balance_end = ?1 WHERE id = ?2",
                params![av, run_id],
            )?;
        }
        Ok(())
    }

    pub fn finalize_pending_balance_run(
        &self,
        run_id: i64,
        balance_start: f64,
        balance_end: f64,
        balance_diff: f64,
        balance_status: &str,
    ) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "UPDATE scenario_runs
             SET balance_start = ?1, balance_end = ?2, balance_diff = ?3, balance_status = ?4
             WHERE id = ?5",
            params![balance_start, balance_end, balance_diff, balance_status, run_id],
        )?;
        conn.execute(
            "DELETE FROM scenario_balance_pending WHERE run_id = ?1",
            params![run_id],
        )?;
        Ok(())
    }

    // ---- Operation Log & System Log ----
    pub fn log_operation(&self, modem_label: &str, action: &str, result: &str) {
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT INTO operation_log(timestamp, modem_label, action, result) VALUES (?1, ?2, ?3, ?4)",
                params![ts, modem_label, action, result],
            );
        }
    }

    pub fn export_operations_csv(&self, target_path: &Path) -> Result<usize> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT timestamp, modem_label, action, result FROM operation_log ORDER BY id DESC",
        )?;
        let mut csv = String::from("\u{FEFF}Время;Модем;Операция;Результат\n");
        let mut count = 0usize;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        for row in rows.flatten() {
            csv.push_str(&format!("{};{};{};{}\n", row.0, row.1, row.2, row.3));
            count += 1;
        }
        std::fs::write(target_path, csv)?;
        Ok(count)
    }

    pub fn log_system(&self, level: &str, modem_label: &str, message: &str) {
        let ts = Local::now().format("%H:%M:%S").to_string();
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT INTO system_log(timestamp, level, modem_label, message) VALUES (?1, ?2, ?3, ?4)",
                params![ts, level, modem_label, message],
            );
        }
    }

    pub fn list_system_log(&self, level_filter: &str) -> Result<Vec<LogRecord>> {
        let conn = self.lock_conn();
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<LogRecord> {
            Ok(LogRecord {
                id: r.get(0)?,
                timestamp: r.get(1)?,
                level: r.get(2)?,
                modem_label: r.get(3)?,
                message: r.get(4)?,
            })
        };
        let rows: Vec<LogRecord> = if level_filter == "ALL" {
            let mut stmt = conn.prepare(
                "SELECT id, timestamp, level, modem_label, message FROM system_log ORDER BY id DESC LIMIT 150",
            )?;
            let mapped = stmt.query_map([], map_row)?;
            mapped.filter_map(Result::ok).collect()
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, timestamp, level, modem_label, message FROM system_log WHERE level = ?1 ORDER BY id DESC LIMIT 150",
            )?;
            let mapped = stmt.query_map(params![level_filter], map_row)?;
            mapped.filter_map(Result::ok).collect()
        };
        Ok(rows)
    }

    pub fn count_system_log_issues(&self) -> (i64, i64) {
        let conn = self.lock_conn();
        let errs = conn.query_row("SELECT COUNT(1) FROM system_log WHERE level = 'ERR'", [], |r| r.get(0)).unwrap_or(0);
        let warns = conn.query_row("SELECT COUNT(1) FROM system_log WHERE level = 'WARN'", [], |r| r.get(0)).unwrap_or(0);
        (errs, warns)
    }

    pub fn clear_system_log(&self) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM system_log", [])?;
        Ok(())
    }

    // ---- SMS Forward Log (persistent deduplication) ----
    pub fn get_sms_id_by_hash(&self, pdu_hash: &str) -> Option<i64> {
        if pdu_hash.trim().is_empty() {
            return None;
        }
        let conn = self.lock_conn();
        conn.query_row(
            "SELECT id FROM sms_messages WHERE pdu_hash = ?1 LIMIT 1",
            params![pdu_hash],
            |r| r.get(0),
        )
        .ok()
    }

    pub fn is_sms_forwarded(&self, sms_id: i64, channel: &str) -> bool {
        if sms_id <= 0 {
            return false;
        }
        let conn = self.lock_conn();
        let cnt: i64 = conn
            .query_row(
                "SELECT COUNT(1) FROM sms_forward_log WHERE sms_id = ?1 AND channel = ?2 AND status IN ('ok', 'skipped')",
                params![sms_id, channel],
                |r| r.get(0),
            )
            .unwrap_or(0);
        cnt > 0
    }

    pub fn record_sms_forward(
        &self,
        sms_id: i64,
        channel: &str,
        target: &str,
        status: &str,
    ) -> Result<()> {
        if sms_id <= 0 {
            return Ok(());
        }
        let conn = self.lock_conn();
        conn.execute(
            "INSERT OR REPLACE INTO sms_forward_log(sms_id, channel, target, status, sent_at)
             VALUES (?1, ?2, ?3, ?4, datetime('now'))",
            params![sms_id, channel, target, status],
        )?;
        Ok(())
    }

    // ---- USSD History (persistent) ----
    #[allow(clippy::too_many_arguments)]
    pub fn insert_ussd_history(
        &self,
        ts: &str,
        modem_imei: &str,
        modem_label: &str,
        port: &str,
        cmd: &str,
        dcs: &str,
        resp: &str,
        raw_trace: &str,
    ) -> Result<()> {
        if self.read_only {
            return Ok(());
        }
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO ussd_history(ts, modem_imei, modem_label, port, cmd, dcs, resp, raw_trace)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![ts, modem_imei, modem_label, port, cmd, dcs, resp, raw_trace],
        )?;
        Ok(())
    }

    pub fn list_ussd_history(&self, limit: i64) -> Result<Vec<UssdHistoryRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, ts, modem_imei, modem_label, port, cmd, dcs, resp, raw_trace
             FROM ussd_history ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit.max(1)], |r| {
                Ok(UssdHistoryRecord {
                    id: r.get(0)?,
                    ts: r.get(1)?,
                    modem_imei: r.get(2)?,
                    modem_label: r.get(3)?,
                    port: r.get(4)?,
                    cmd: r.get(5)?,
                    dcs: r.get(6)?,
                    resp: r.get(7)?,
                    raw_trace: r.get(8)?,
                })
            })?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    }

    pub fn count_ussd_history(&self) -> i64 {
        let conn = self.lock_conn();
        conn.query_row("SELECT COUNT(1) FROM ussd_history", [], |r| r.get(0))
            .unwrap_or(0)
    }

    pub fn clear_ussd_history(&self) -> Result<()> {
        if self.read_only {
            return Ok(());
        }
        let conn = self.lock_conn();
        conn.execute("DELETE FROM ussd_history", [])?;
        Ok(())
    }

    // ---- AT Terminal History (persistent) ----
    pub fn insert_at_history(
        &self,
        ts: &str,
        modem_imei: &str,
        port: &str,
        cmd: &str,
        response: &str,
        is_error: bool,
    ) -> Result<()> {
        if self.read_only {
            return Ok(());
        }
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO at_history(ts, modem_imei, port, cmd, response, is_error)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![ts, modem_imei, port, cmd, response, is_error as i32],
        )?;
        Ok(())
    }

    pub fn list_at_history(&self, limit: i64) -> Result<Vec<AtHistoryRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, ts, modem_imei, port, cmd, response, is_error
             FROM at_history ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit.max(1)], |r| {
                Ok(AtHistoryRecord {
                    id: r.get(0)?,
                    ts: r.get(1)?,
                    modem_imei: r.get(2)?,
                    port: r.get(3)?,
                    cmd: r.get(4)?,
                    response: r.get(5)?,
                    is_error: r.get::<_, i32>(6)? != 0,
                })
            })?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    }

    pub fn count_at_history(&self) -> i64 {
        let conn = self.lock_conn();
        conn.query_row("SELECT COUNT(1) FROM at_history", [], |r| r.get(0))
            .unwrap_or(0)
    }

    pub fn clear_at_history(&self) -> Result<()> {
        if self.read_only {
            return Ok(());
        }
        let conn = self.lock_conn();
        conn.execute("DELETE FROM at_history", [])?;
        Ok(())
    }
}
