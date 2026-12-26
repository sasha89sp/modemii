use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub type ComOwnerSlot = Arc<Mutex<Option<(String, Instant)>>>;

/// Guard holding the shared COM mutex and automatically clearing the active owner tag on drop.
pub struct ComLockGuard<'a> {
    _guard: MutexGuard<'a, ()>,
    owner_slot: ComOwnerSlot,
}

impl Drop for ComLockGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut slot) = self.owner_slot.lock() {
            *slot = None;
        }
    }
}

pub fn describe_com_lock_owner(owner_slot: &ComOwnerSlot) -> String {
    match owner_slot.lock().ok().and_then(|g| g.clone()) {
        Some((label, started)) => format!("{label} ({}с)", started.elapsed().as_secs()),
        None => "свободен".to_string(),
    }
}

/// Attempts to acquire the shared COM mutex immediately without blocking.
pub fn try_acquire_com_lock<'a>(
    mutex: &'a Mutex<()>,
    owner_slot: &ComOwnerSlot,
    label: &str,
) -> Option<ComLockGuard<'a>> {
    let guard = mutex.try_lock().ok()?;
    if let Ok(mut slot) = owner_slot.lock() {
        *slot = Some((label.to_string(), Instant::now()));
    }
    Some(ComLockGuard {
        _guard: guard,
        owner_slot: owner_slot.clone(),
    })
}

/// Acquires the shared COM mutex with a hard timeout so a hung Windows serial driver
/// never silently freezes the whole application UI queue forever.
pub fn acquire_com_lock<'a>(
    mutex: &'a Mutex<()>,
    owner_slot: &ComOwnerSlot,
    label: &str,
    timeout: Duration,
) -> Result<ComLockGuard<'a>, String> {
    let deadline = Instant::now() + timeout;
    loop {
        match mutex.try_lock() {
            Ok(guard) => {
                if let Ok(mut slot) = owner_slot.lock() {
                    *slot = Some((label.to_string(), Instant::now()));
                }
                return Ok(ComLockGuard {
                    _guard: guard,
                    owner_slot: owner_slot.clone(),
                });
            }
            Err(std::sync::TryLockError::Poisoned(_)) => {
                return Err("COM lock poisoned — выполните перезапуск программы".to_string());
            }
            Err(std::sync::TryLockError::WouldBlock) => {
                if Instant::now() >= deadline {
                    let holder = describe_com_lock_owner(owner_slot);
                    return Err(format!(
                        "COM-порт занят операцией «{holder}» (таймаут {}с). Нажмите «Сброс USB (Админ)» или «Перезапуск программы».",
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    }
}
