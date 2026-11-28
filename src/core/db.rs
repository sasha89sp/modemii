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
}

#[derive(Debug, Clone)]
pub struct CallHistoryRecord {
    pub id: i64,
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
}

#[derive(Debug, Clone)]
pub struct LogRecord {
    pub id: i64,
    pub timestamp: String,
    pub level: String,
    pub modem_label: String,
    pub message: String,
}

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open_and_migrate(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            CREATE TABLE IF NOT EXISTS schema_meta (
                version INTEGER PRIMARY KEY,
                applied_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS sms_messages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                modem_imei TEXT NOT NULL,
                folder TEXT NOT NULL,
                sender TEXT NOT NULL,
                body TEXT NOT NULL,
                timestamp TEXT NOT NULL,
                unread INTEGER NOT NULL DEFAULT 1,
                status_report TEXT,
                pdu_hash TEXT UNIQUE
            );
            CREATE TABLE IF NOT EXISTS sms_tombstones (
                pdu_hash TEXT PRIMARY KEY,
                deleted_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS call_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                modem_imei TEXT NOT NULL,
                modem_label TEXT NOT NULL,
                number TEXT NOT NULL,
                contact_name TEXT,
                direction TEXT NOT NULL,
                duration_sec INTEGER NOT NULL,
                timestamp TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS contacts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                number TEXT NOT NULL,
                storage TEXT NOT NULL,
                sim_index INTEGER
            );
            CREATE TABLE IF NOT EXISTS scenario_runs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp TEXT NOT NULL,
                modem_label TEXT NOT NULL,
                imei TEXT NOT NULL,
                imsi TEXT NOT NULL,
                scenario_name TEXT NOT NULL,
                own_number TEXT,
                balance_start REAL,
                balance_end REAL,
                balance_diff REAL,
                balance_status TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS operation_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp TEXT NOT NULL,
                modem_label TEXT NOT NULL,
                action TEXT NOT NULL,
                result TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS system_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp TEXT NOT NULL,
                level TEXT NOT NULL,
                modem_label TEXT NOT NULL,
                message TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS imsi_number_cache (
                imsi TEXT PRIMARY KEY,
                phone_number TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            INSERT OR IGNORE INTO schema_meta(version, applied_at) VALUES (1, datetime('now'));
            ",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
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
        let conn = self.conn.lock().expect("db lock");
        let tomb: i64 = conn.query_row(
            "SELECT COUNT(1) FROM sms_tombstones WHERE pdu_hash = ?1",
            params![pdu_hash],
            |r| r.get(0),
        )?;
        if tomb > 0 {
            return Ok(false);
        }
        let changed = conn.execute(
            "INSERT OR IGNORE INTO sms_messages(modem_imei, folder, sender, body, timestamp, unread, pdu_hash)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![modem_imei, folder, sender, body, timestamp, unread as i32, pdu_hash],
        )?;
        Ok(changed > 0)
    }

    pub fn list_sms(&self, folder: &str) -> Result<Vec<SmsRecord>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, modem_imei, folder, sender, body, timestamp, unread, COALESCE(pdu_hash, '')
             FROM sms_messages WHERE folder = ?1 ORDER BY id DESC LIMIT 200",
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
                })
            })?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    }

    pub fn move_sms_folder(&self, id: i64, folder: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("UPDATE sms_messages SET folder = ?1 WHERE id = ?2", params![folder, id])?;
        Ok(())
    }

    pub fn mark_sms_read(&self, id: i64) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("UPDATE sms_messages SET unread = 0 WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn permanently_delete_sms(&self, id: i64, pdu_hash: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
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
        let conn = self.conn.lock().expect("db lock");
        conn.query_row("SELECT COUNT(1) FROM sms_tombstones", [], |r| r.get(0))
            .unwrap_or(0)
    }

    pub fn unread_sms_count(&self) -> i64 {
        let conn = self.conn.lock().expect("db lock");
        conn.query_row(
            "SELECT COUNT(1) FROM sms_messages WHERE folder = 'inbox' AND unread = 1",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0)
    }

    // ---- IMSI Own Number Cache ----
    pub fn get_cached_own_number(&self, imsi: &str) -> Option<String> {
        let key = imsi.trim();
        if key.is_empty() || key == "—" {
            return None;
        }
        let conn = self.conn.lock().expect("db lock");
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
        let conn = self.conn.lock().expect("db lock");
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let _ = conn.execute(
            "INSERT INTO imsi_number_cache(imsi, phone_number, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(imsi) DO UPDATE SET phone_number = excluded.phone_number, updated_at = excluded.updated_at",
            params![key, num, ts],
        );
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
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO call_history(modem_imei, modem_label, number, contact_name, direction, duration_sec, timestamp)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![modem_imei, modem_label, number, contact, direction, duration_sec, ts],
        )?;
        Ok(())
    }

    pub fn list_calls(&self) -> Result<Vec<CallHistoryRecord>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, modem_label, number, COALESCE(contact_name, ''), direction, duration_sec, timestamp
             FROM call_history ORDER BY id DESC LIMIT 100",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(CallHistoryRecord {
                    id: r.get(0)?,
                    modem_label: r.get(1)?,
                    number: r.get(2)?,
                    contact_name: r.get(3)?,
                    direction: r.get(4)?,
                    duration_sec: r.get(5)?,
                    timestamp: r.get(6)?,
                })
            })?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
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
        let conn = self.conn.lock().expect("db lock");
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
            "SELECT id, name, number, storage, sim_index FROM contacts WHERE id = ?1",
            params![id],
            |r| {
                let idx: Option<i64> = r.get(4)?;
                Ok(ContactRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    number: r.get(2)?,
                    storage: r.get(3)?,
                    sim_index: idx.and_then(|v| if v > 0 { Some(v as u32) } else { None }),
                })
            },
        )
        .ok()
    }

    pub fn list_contacts(&self) -> Result<Vec<ContactRecord>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt =
            conn.prepare("SELECT id, name, number, storage, sim_index FROM contacts ORDER BY name ASC")?;
        let rows = stmt
            .query_map([], |r| {
                let idx: Option<i64> = r.get(4)?;
                Ok(ContactRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    number: r.get(2)?,
                    storage: r.get(3)?,
                    sim_index: idx.and_then(|v| if v > 0 { Some(v as u32) } else { None }),
                })
            })?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    }

    pub fn delete_contact(&self, id: i64) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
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

    // ---- Scenarios ----
    pub fn insert_scenario_run(&self, r: &ScenarioRunResult) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        let status = if r.balance_matched { "СОВПАЛ" } else { "НЕ СОВПАЛ" };
        conn.execute(
            "INSERT INTO scenario_runs(timestamp, modem_label, imei, imsi, scenario_name, own_number, balance_start, balance_end, balance_diff, balance_status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                r.timestamp, r.modem_label, r.imei, r.imsi, r.scenario_name, r.own_number,
                r.balance_start, r.balance_end, r.balance_diff, status
            ],
        )?;
        Ok(())
    }

    pub fn list_scenario_runs(&self) -> Result<Vec<ScenarioRunResult>> {
        let conn = self.conn.lock().expect("db lock");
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
                })
            })?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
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
        let conn = self.conn.lock().expect("db lock");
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
        let conn = self.conn.lock().expect("db lock");
        let sql = if level_filter == "ALL" {
            "SELECT id, timestamp, level, modem_label, message FROM system_log ORDER BY id DESC LIMIT 150"
        } else {
            "SELECT id, timestamp, level, modem_label, message FROM system_log WHERE level = ?1 ORDER BY id DESC LIMIT 150"
        };
        let mut stmt = conn.prepare(sql)?;
        let rows: Vec<LogRecord> = if level_filter == "ALL" {
            stmt.query_map([], |r| {
                Ok(LogRecord {
                    id: r.get(0)?,
                    timestamp: r.get(1)?,
                    level: r.get(2)?,
                    modem_label: r.get(3)?,
                    message: r.get(4)?,
                })
            })?
            .filter_map(Result::ok)
            .collect()
        } else {
            stmt.query_map(params![level_filter], |r| {
                Ok(LogRecord {
                    id: r.get(0)?,
                    timestamp: r.get(1)?,
                    level: r.get(2)?,
                    modem_label: r.get(3)?,
                    message: r.get(4)?,
                })
            })?
            .filter_map(Result::ok)
            .collect()
        };
        Ok(rows)
    }

    pub fn clear_system_log(&self) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("DELETE FROM system_log", [])?;
        Ok(())
    }
}
