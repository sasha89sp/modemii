use anyhow::{anyhow, Result};
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

pub const CURRENT_DB_VERSION: i32 = 5;

/// Opens SQLite in writable WAL mode with transactional `PRAGMA user_version` migrations,
/// or safely in `mode=ro&immutable=1` read-only mode when data directory is unwritable or newer.
pub fn open_and_migrate_connection(
    path: &Path,
    force_read_only: bool,
) -> Result<(Connection, bool, Option<String>)> {
    if force_read_only {
        let conn = open_readonly_connection(path)?;
        return Ok((conn, true, None));
    }

    let mut conn = Connection::open(path)?;
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA foreign_keys = ON;
        PRAGMA busy_timeout = 5000;
        PRAGMA cache_size = -2000;
        PRAGMA mmap_size = 0;
        ",
    )?;

    let user_version: i32 = conn.query_row("PRAGMA user_version;", [], |r| r.get(0))?;
    if user_version > CURRENT_DB_VERSION {
        drop(conn);
        let ro_conn = open_readonly_connection(path)?;
        let msg = format!(
            "База данных (схема v{user_version}) создана более новой версией программы. Обновите программу. БД открыта только на чтение."
        );
        return Ok((ro_conn, true, Some(msg)));
    }

    if user_version < 1 {
        let tx = conn.transaction()?;
        tx.execute_batch(
            "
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
            PRAGMA user_version = 1;
            ",
        )?;
        tx.commit()?;
    }

    if user_version < 2 {
        let tx = conn.transaction()?;
        tx.execute_batch(
            "
            CREATE INDEX IF NOT EXISTS idx_sms_folder_id ON sms_messages(folder, id DESC);
            CREATE INDEX IF NOT EXISTS idx_syslog_level_id ON system_log(level, id DESC);
            CREATE INDEX IF NOT EXISTS idx_contacts_number ON contacts(number);
            INSERT OR IGNORE INTO schema_meta(version, applied_at) VALUES (2, datetime('now'));
            PRAGMA user_version = 2;
            ",
        )?;
        tx.commit()?;
    }

    if user_version < 3 {
        let tx = conn.transaction()?;
        for col in ["work_phone", "home_phone", "email", "notes"] {
            let sql = format!("ALTER TABLE contacts ADD COLUMN {col} TEXT NOT NULL DEFAULT ''");
            let _ = tx.execute(&sql, []);
        }
        tx.execute_batch(
            "
            INSERT OR IGNORE INTO schema_meta(version, applied_at) VALUES (3, datetime('now'));
            PRAGMA user_version = 3;
            ",
        )?;
        tx.commit()?;
    }

    if user_version < 4 {
        let tx = conn.transaction()?;
        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS sms_forward_log (
                sms_id INTEGER NOT NULL,
                channel TEXT NOT NULL,
                target TEXT NOT NULL,
                status TEXT NOT NULL,
                sent_at TEXT NOT NULL,
                PRIMARY KEY (sms_id, channel)
            );
            INSERT OR IGNORE INTO schema_meta(version, applied_at) VALUES (4, datetime('now'));
            PRAGMA user_version = 4;
            ",
        )?;
        tx.commit()?;
    }

    if user_version < 5 {
        let tx = conn.transaction()?;
        let _ = tx.execute(
            "ALTER TABLE sms_messages ADD COLUMN received_epoch_ms INTEGER NOT NULL DEFAULT 0",
            [],
        );
        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS scenario_balance_pending (
                run_id INTEGER PRIMARY KEY,
                imei TEXT NOT NULL,
                modem_label TEXT NOT NULL,
                scenario_name TEXT NOT NULL,
                before_req_ms INTEGER NOT NULL,
                after_req_ms INTEGER NOT NULL,
                before_val REAL,
                after_val REAL,
                need_before INTEGER NOT NULL,
                need_after INTEGER NOT NULL,
                baseline_sms_id INTEGER NOT NULL,
                sender_filter TEXT NOT NULL DEFAULT '',
                before_sms_id INTEGER,
                after_sms_id INTEGER,
                expires_at_ms INTEGER NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_pending_bal_exp ON scenario_balance_pending(expires_at_ms);
            INSERT OR IGNORE INTO schema_meta(version, applied_at) VALUES (5, datetime('now'));
            PRAGMA user_version = 5;
            ",
        )?;
        tx.commit()?;
    }

    if user_version < 6 {
        let tx = conn.transaction()?;
        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS ussd_history (
                id INTEGER PRIMARY KEY,
                ts TEXT NOT NULL,
                modem_imei TEXT NOT NULL DEFAULT '',
                modem_label TEXT NOT NULL DEFAULT '',
                port TEXT NOT NULL DEFAULT '',
                cmd TEXT NOT NULL,
                dcs TEXT NOT NULL DEFAULT '',
                resp TEXT NOT NULL DEFAULT '',
                raw_trace TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE IF NOT EXISTS at_history (
                id INTEGER PRIMARY KEY,
                ts TEXT NOT NULL,
                modem_imei TEXT NOT NULL DEFAULT '',
                port TEXT NOT NULL DEFAULT '',
                cmd TEXT NOT NULL,
                response TEXT NOT NULL DEFAULT '',
                is_error INTEGER NOT NULL DEFAULT 0
            );
            INSERT OR IGNORE INTO schema_meta(version, applied_at) VALUES (6, datetime('now'));
            PRAGMA user_version = 6;
            ",
        )?;
        tx.commit()?;
    }

    Ok((conn, false, None))
}

fn open_readonly_connection(path: &Path) -> Result<Connection> {
    if !path.exists() {
        // Fallback in-memory empty schema so the UI still launches cleanly in read-only mode
        let conn = Connection::open_in_memory()?;
        let (mem, _, _) = init_in_memory_schema(conn)?;
        return Ok(mem);
    }
    let uri = format!(
        "file:{}?mode=ro&immutable=1",
        path.to_string_lossy().replace('\\', "/").replace(' ', "%20")
    );
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
    let conn = Connection::open_with_flags(&uri, flags)
        .or_else(|_| Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY))?;
    Ok(conn)
}

fn init_in_memory_schema(conn: Connection) -> Result<(Connection, bool, Option<String>)> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS sms_messages (id INTEGER PRIMARY KEY, modem_imei TEXT, folder TEXT, sender TEXT, body TEXT, timestamp TEXT, unread INTEGER, status_report TEXT, pdu_hash TEXT, received_epoch_ms INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE IF NOT EXISTS sms_tombstones (pdu_hash TEXT PRIMARY KEY, deleted_at TEXT);
        CREATE TABLE IF NOT EXISTS call_history (id INTEGER PRIMARY KEY, modem_imei TEXT, modem_label TEXT, number TEXT, contact_name TEXT, direction TEXT, duration_sec INTEGER, timestamp TEXT);
        CREATE TABLE IF NOT EXISTS contacts (id INTEGER PRIMARY KEY, name TEXT, number TEXT, storage TEXT, sim_index INTEGER, work_phone TEXT DEFAULT '', home_phone TEXT DEFAULT '', email TEXT DEFAULT '', notes TEXT DEFAULT '');
        CREATE TABLE IF NOT EXISTS scenario_runs (id INTEGER PRIMARY KEY, timestamp TEXT, modem_label TEXT, imei TEXT, imsi TEXT, scenario_name TEXT, own_number TEXT, balance_start REAL, balance_end REAL, balance_diff REAL, balance_status TEXT);
        CREATE TABLE IF NOT EXISTS operation_log (id INTEGER PRIMARY KEY, timestamp TEXT, modem_label TEXT, action TEXT, result TEXT);
        CREATE TABLE IF NOT EXISTS system_log (id INTEGER PRIMARY KEY, timestamp TEXT, level TEXT, modem_label TEXT, message TEXT);
        CREATE TABLE IF NOT EXISTS imsi_number_cache (imsi TEXT PRIMARY KEY, phone_number TEXT, updated_at TEXT);
        CREATE TABLE IF NOT EXISTS sms_forward_log (sms_id INTEGER NOT NULL, channel TEXT NOT NULL, target TEXT NOT NULL, status TEXT NOT NULL, sent_at TEXT NOT NULL, PRIMARY KEY (sms_id, channel));
        CREATE TABLE IF NOT EXISTS scenario_balance_pending (run_id INTEGER PRIMARY KEY, imei TEXT NOT NULL, modem_label TEXT NOT NULL, scenario_name TEXT NOT NULL, before_req_ms INTEGER NOT NULL, after_req_ms INTEGER NOT NULL, before_val REAL, after_val REAL, need_before INTEGER NOT NULL, need_after INTEGER NOT NULL, baseline_sms_id INTEGER NOT NULL, sender_filter TEXT NOT NULL DEFAULT '', before_sms_id INTEGER, after_sms_id INTEGER, expires_at_ms INTEGER NOT NULL, created_at TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS ussd_history (id INTEGER PRIMARY KEY, ts TEXT NOT NULL, modem_imei TEXT NOT NULL DEFAULT '', modem_label TEXT NOT NULL DEFAULT '', port TEXT NOT NULL DEFAULT '', cmd TEXT NOT NULL, dcs TEXT NOT NULL DEFAULT '', resp TEXT NOT NULL DEFAULT '', raw_trace TEXT NOT NULL DEFAULT '');
        CREATE TABLE IF NOT EXISTS at_history (id INTEGER PRIMARY KEY, ts TEXT NOT NULL, modem_imei TEXT NOT NULL DEFAULT '', port TEXT NOT NULL DEFAULT '', cmd TEXT NOT NULL, response TEXT NOT NULL DEFAULT '', is_error INTEGER NOT NULL DEFAULT 0);
        ",
    )?;
    Ok((conn, true, None))
}

/// Creates a consistent, standalone SQLite snapshot using `VACUUM INTO` (no live `-wal`/`-shm`).
pub fn vacuum_into_snapshot(conn: &Connection, dest: &Path) -> Result<()> {
    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let dest_str = dest
        .to_str()
        .ok_or_else(|| anyhow!("Некорректный путь снапшота БД"))?;
    conn.execute("VACUUM INTO ?1", [dest_str])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::db::Database;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_db(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("huawei_e173_db_{tag}_{nanos}.db"))
    }

    #[test]
    fn test_db_migrations_and_user_version() {
        let p = tmp_db("migrate");
        let (db, warn) = Database::open_checked(&p, false).unwrap();
        assert!(warn.is_none());
        assert!(!db.is_read_only());
        assert_eq!(db.schema_user_version(), CURRENT_DB_VERSION);

        db.log_system("INFO", "TestModem", "Migration check");
        let logs = db.list_system_log("INFO").unwrap();
        assert_eq!(logs.len(), 1);
        db.checkpoint_truncate();

        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(format!("{}-wal", p.display()));
        let _ = std::fs::remove_file(format!("{}-shm", p.display()));
    }

    #[test]
    fn test_db_downgrade_switches_to_readonly() {
        let p = tmp_db("downgrade");
        {
            let conn = Connection::open(&p).unwrap();
            let future_ver = CURRENT_DB_VERSION + 3;
            conn.execute_batch(&format!("PRAGMA user_version = {future_ver};"))
                .unwrap();
        }
        let (db, warn) = Database::open_checked(&p, false).unwrap();
        assert!(db.is_read_only());
        assert!(warn.is_some());

        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn test_db_vacuum_into_snapshot() {
        let p = tmp_db("snap_src");
        let snap = tmp_db("snap_dst");
        let db = Database::open_and_migrate(&p).unwrap();
        db.log_system("INFO", "M1", "Snapshot payload");
        db.snapshot_to(&snap).unwrap();
        assert!(snap.exists());

        let snap_db = Database::open_and_migrate(&snap).unwrap();
        let rows = snap_db.list_system_log("ALL").unwrap();
        assert_eq!(rows.len(), 1);

        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(&snap);
    }
}
