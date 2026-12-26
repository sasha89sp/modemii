use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub type ComOwnerSlot = Arc<Mutex<Option<(String, Instant)>>>;

struct PortLockEntry {
    locked: AtomicBool,
    owner: Mutex<Option<(String, Instant)>>,
}

/// Lock-free per-port registry so multiple modems (e.g. COM22 and COM23) execute
/// AT/USSD/SMS/Calls in true parallel without blocking one another.
#[derive(Default)]
pub struct PortLockRegistry {
    entries: Mutex<HashMap<String, Arc<PortLockEntry>>>,
}

pub struct PortLockGuard {
    entry: Arc<PortLockEntry>,
}

impl Drop for PortLockGuard {
    fn drop(&mut self) {
        if let Ok(mut slot) = self.entry.owner.lock() {
            *slot = None;
        }
        self.entry.locked.store(false, Ordering::SeqCst);
    }
}

fn normalize_port_key(port: &str) -> String {
    let trimmed = port.trim().to_ascii_uppercase();
    if trimmed.is_empty() || trimmed == "—" {
        "__GLOBAL__".to_string()
    } else {
        trimmed
    }
}

impl PortLockRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    fn entry_for(&self, port: &str) -> Arc<PortLockEntry> {
        let key = normalize_port_key(port);
        let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        map.entry(key)
            .or_insert_with(|| {
                Arc::new(PortLockEntry {
                    locked: AtomicBool::new(false),
                    owner: Mutex::new(None),
                })
            })
            .clone()
    }

    pub fn lock_owner(&self, port: &str) -> Option<String> {
        let entry = self.entry_for(port);
        if !entry.locked.load(Ordering::SeqCst) {
            return None;
        }
        let desc = match entry.owner.lock().ok().and_then(|g| g.clone()) {
            Some((lbl, started)) => format!("Занят операцией «{lbl}» ({}с)", started.elapsed().as_secs()),
            None => "Порт занят активной операцией".to_string(),
        };
        Some(desc)
    }

    pub fn try_acquire(&self, port: &str, label: &str) -> Option<PortLockGuard> {
        let entry = self.entry_for(port);
        entry
            .locked
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()?;
        if let Ok(mut slot) = entry.owner.lock() {
            *slot = Some((label.to_string(), Instant::now()));
        }
        Some(PortLockGuard { entry })
    }

    pub fn acquire(&self, port: &str, label: &str, timeout: Duration) -> Result<PortLockGuard, String> {
        let key = normalize_port_key(port);
        let entry = self.entry_for(&key);
        let deadline = Instant::now() + timeout;
        loop {
            if entry
                .locked
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                if let Ok(mut slot) = entry.owner.lock() {
                    *slot = Some((label.to_string(), Instant::now()));
                }
                return Ok(PortLockGuard { entry });
            }
            if Instant::now() >= deadline {
                let holder = match entry.owner.lock().ok().and_then(|g| g.clone()) {
                    Some((lbl, started)) => format!("{lbl} ({}с)", started.elapsed().as_secs()),
                    None => "занят".to_string(),
                };
                return Err(format!(
                    "Порт {key} занят операцией «{holder}» (таймаут {}с). Нажмите «Сброс USB» или «Перезапуск программы».",
                    timeout.as_secs()
                ));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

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
