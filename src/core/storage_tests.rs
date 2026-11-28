use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_test_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("huawei_e173_studio_{tag}_{nanos}"));
    let _ = fs::create_dir_all(&dir);
    dir
}

#[test]
fn test_parse_launch_args_flags() {
    let opts = parse_launch_args([
        "HuaweiE173Studio.exe",
        "--minimized",
        "--data-dir",
        "D:\\ModemData",
    ]);
    assert!(opts.start_minimized);
    assert_eq!(opts.custom_data_dir, Some(PathBuf::from("D:\\ModemData")));

    let opts2 = parse_launch_args(["app.exe", "--data-dir=C:\\TestData"]);
    assert!(!opts2.start_minimized);
    assert_eq!(opts2.custom_data_dir, Some(PathBuf::from("C:\\TestData")));
}

#[test]
fn test_atomic_save_preserves_unknown_fields_and_lazy_dirs() {
    let dir = temp_test_dir("atomic_unknown");
    let storage = PortableStorage::initialize_with_dir(Some(dir.clone())).unwrap();
    assert!(!storage.is_read_only());
    // Lazy dirs should NOT be created on first launch
    assert!(!dir.join("Exports").exists());
    assert!(!dir.join("Backups").exists());
    assert!(!dir.join("Logs").exists());

    // Write settings with an unknown custom field from a future version
    let raw = r#"{
        "schema_version": 6,
        "app_version": "1.3.0",
        "baud_rate": 57600,
        "future_custom_flag": true,
        "future_nested": {"k": 42}
    }"#;
    fs::write(storage.settings_path(), raw).unwrap();

    let loaded = storage.load_or_migrate_settings().unwrap();
    assert_eq!(loaded.baud_rate, 57600);
    assert_eq!(loaded.schema_version, CURRENT_SETTINGS_SCHEMA);
    assert_eq!(
        loaded.extra.get("future_custom_flag"),
        Some(&serde_json::Value::Bool(true))
    );

    // Temp file should have been renamed cleanly
    assert!(!dir.join("settings.json.tmp").exists());
    // Re-read from disk to ensure unknown fields persisted through atomic save
    let saved_raw = fs::read_to_string(storage.settings_path()).unwrap();
    assert!(saved_raw.contains("future_custom_flag"));
    assert!(saved_raw.contains("future_nested"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_downgrade_guard_blocks_write() {
    let dir = temp_test_dir("downgrade");
    let storage = PortableStorage::initialize_with_dir(Some(dir.clone())).unwrap();

    let future_schema = CURRENT_SETTINGS_SCHEMA + 5;
    let raw = format!(
        r#"{{"schema_version": {future_schema}, "app_version": "9.9.9", "baud_rate": 115200}}"#
    );
    fs::write(storage.settings_path(), &raw).unwrap();

    let loaded = storage.load_or_migrate_settings().unwrap();
    assert!(storage.is_read_only());
    assert!(storage.warning_banner().is_some());
    assert_eq!(loaded.schema_version, future_schema);
    // Attempt to save must be rejected
    assert!(storage.save_settings(&loaded).is_err());

    let _ = fs::remove_dir_all(&dir);
}
