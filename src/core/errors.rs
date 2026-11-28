use thiserror::Error;

/// Structured application error type for Core and Platform layers.
#[derive(Debug, Error)]
pub enum AppError {
    #[error("Папка данных недоступна для записи: {0}")]
    ReadOnlyDataDir(String),

    #[error("Данные созданы более новой версией программы (схема {found}, поддерживается {supported}). Обновите программу.")]
    DowngradeBlocked { found: u32, supported: u32 },

    #[error("Ошибка базы данных SQLite: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("Ошибка файловой системы: {0}")]
    Io(#[from] std::io::Error),

    #[error("Ошибка формата настроек JSON: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Ошибка модема: {0}")]
    Modem(String),

    #[error("Ошибка синхронизации: {0}")]
    Sync(String),
}

impl AppError {
    /// Returns a concise, user-safe message suitable for displaying in the UI.
    pub fn user_message(&self) -> String {
        match self {
            AppError::ReadOnlyDataDir(_) => {
                "Перенесите программу в папку с правом записи или запустите с --data-dir <путь>."
                    .to_string()
            }
            AppError::DowngradeBlocked { .. } => {
                "Данные созданы более новой версией программы. Обновите программу (включён режим только для чтения)."
                    .to_string()
            }
            other => other.to_string(),
        }
    }
}
