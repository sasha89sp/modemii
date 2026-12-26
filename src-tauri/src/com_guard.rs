use chrono::Local;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

pub type ComOwnerSlot = Arc<Mutex<Option<(String, Instant)>>>;

const SLOW_LOCK_THRESHOLD_MS: u64 = 250;
const MAX_CONTENTION_HISTORY: usize = 40;

#[derive(Debug, Clone)]
pub struct PortLockSnapshot {
    pub port: String,
    pub owner: String,
    pub held_ms: u64,
}

#[derive(Debug, Clone)]
pub struct LockContentionEvent {
    pub ts: String,
    pub target: String,
    pub requester: String,
    pub holder: String,
    pub waited_ms: u64,
    pub timed_out: bool,
}

static CONTENTION_HISTORY: OnceLock<Mutex<VecDeque<LockContentionEvent>>> = OnceLock::new();
static CONTENTION_PENDING: OnceLock<Mutex<VecDeque<LockContentionEvent>>> = OnceLock::new();

fn contention_history() -> &'static Mutex<VecDeque<LockContentionEvent>> {
    CONTENTION_HISTORY.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn contention_pending() -> &'static Mutex<VecDeque<LockContentionEvent>> {
    CONTENTION_PENDING.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn record_contention(target: &str, requester: &str, holder: &str, waited_ms: u64, timed_out: bool) {
    let ev = LockContentionEvent {
        ts: Local::now().format("%H:%M:%S.%3f").to_string(),
        target: target.to_string(),
        requester: requester.to_string(),
        holder: if holder.trim().is_empty() {
            "неизвестно".to_string()
        } else {
            holder.to_string()
        },
        waited_ms,
        timed_out,
    };
    if let Ok(mut hist) = contention_history().lock() {
        if hist.len() >= MAX_CONTENTION_HISTORY {
            hist.pop_front();
        }
        hist.push_back(ev.clone());
    }
    if let Ok(mut pend) = contention_pending().lock() {
        if pend.len() >= MAX_CONTENTION_HISTORY {
            pend.pop_front();
        }
        pend.push_back(ev);
    }
}

pub fn drain_pending_contentions() -> Vec<LockContentionEvent> {
    let Ok(mut pend) = contention_pending().lock() else {
        return Vec::new();
    };
    pend.drain(..).collect()
}

pub fn recent_contentions() -> Vec<LockContentionEvent> {
    contention_history()
        .lock()
        .map(|h| h.iter().cloned().collect())
        .unwrap_or_default()
}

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

    pub fn snapshot(&self) -> Vec<PortLockSnapshot> {
        let pairs: Vec<(String, Arc<PortLockEntry>)> = {
            let map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            map.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
        };
        let mut out = Vec::new();
        for (port, entry) in pairs {
            if entry.locked.load(Ordering::SeqCst) {
                let (owner, held_ms) = match entry.owner.lock().ok().and_then(|g| g.clone()) {
                    Some((lbl, started)) => (lbl, started.elapsed().as_millis() as u64),
                    None => ("активно".to_string(), 0),
                };
                out.push(PortLockSnapshot {
                    port,
                    owner,
                    held_ms,
                });
            }
        }
        out.sort_by(|a, b| a.port.cmp(&b.port));
        out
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
        let start = Instant::now();
        let deadline = start + timeout;
        let mut last_holder = String::new();
        loop {
            if entry
                .locked
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                let waited_ms = start.elapsed().as_millis() as u64;
                if waited_ms >= SLOW_LOCK_THRESHOLD_MS {
                    record_contention(&key, label, &last_holder, waited_ms, false);
                }
                if let Ok(mut slot) = entry.owner.lock() {
                    *slot = Some((label.to_string(), Instant::now()));
                }
                return Ok(PortLockGuard { entry });
            }
            if last_holder.is_empty() {
                if let Some((lbl, started)) = entry.owner.lock().ok().and_then(|g| g.clone()) {
                    last_holder = format!("{lbl} ({}мс)", started.elapsed().as_millis());
                }
            }
            if Instant::now() >= deadline {
                let waited_ms = start.elapsed().as_millis() as u64;
                let holder = match entry.owner.lock().ok().and_then(|g| g.clone()) {
                    Some((lbl, started)) => format!("{lbl} ({}с)", started.elapsed().as_secs()),
                    None => if last_holder.is_empty() { "занят".to_string() } else { last_holder },
                };
                record_contention(&key, label, &holder, waited_ms, true);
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
    let start = Instant::now();
    let deadline = start + timeout;
    let mut last_holder = String::new();
    loop {
        match mutex.try_lock() {
            Ok(guard) => {
                let waited_ms = start.elapsed().as_millis() as u64;
                if waited_ms >= SLOW_LOCK_THRESHOLD_MS {
                    record_contention("COM_MUTEX", label, &last_holder, waited_ms, false);
                }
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
                if last_holder.is_empty() {
                    last_holder = describe_com_lock_owner(owner_slot);
                }
                if Instant::now() >= deadline {
                    let waited_ms = start.elapsed().as_millis() as u64;
                    let holder = describe_com_lock_owner(owner_slot);
                    record_contention("COM_MUTEX", label, &holder, waited_ms, true);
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
