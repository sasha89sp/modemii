use anyhow::Result;
use rusqlite::{params, Connection};
use std::path::Path;
use std::sync::Mutex;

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
            INSERT OR IGNORE INTO schema_meta(version, applied_at) VALUES (1, datetime('now'));
            ",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn is_tombstoned(&self, pdu_hash: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let count: i64 = conn.query_row(
            "SELECT COUNT(1) FROM sms_tombstones WHERE pdu_hash = ?1",
            params![pdu_hash],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    pub fn permanently_delete_sms(&self, id: i64, pdu_hash: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        if let Some(hash) = pdu_hash {
            conn.execute(
                "INSERT OR IGNORE INTO sms_tombstones(pdu_hash, deleted_at) VALUES (?1, datetime('now'))",
                params![hash],
            )?;
        }
        conn.execute("DELETE FROM sms_messages WHERE id = ?1", params![id])?;
        Ok(())
    }
}
