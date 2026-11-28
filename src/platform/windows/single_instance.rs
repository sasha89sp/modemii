use sha2::{Digest, Sha256};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::Threading::CreateMutexW;

/// Guard holding the Windows named Mutex and local IPC port file for single-instance enforcement.
pub struct WindowsSingleInstanceGuard {
    mutex_handle: HANDLE,
    port_file: Option<PathBuf>,
}

// SAFETY: HANDLE is only closed on Drop when the application exits.
unsafe impl Send for WindowsSingleInstanceGuard {}

impl Drop for WindowsSingleInstanceGuard {
    fn drop(&mut self) {
        if let Some(ref p) = self.port_file {
            let _ = fs::remove_file(p);
        }
        if !self.mutex_handle.is_null() {
            unsafe {
                CloseHandle(self.mutex_handle);
            }
        }
    }
}

pub enum SingleInstanceOutcome {
    Primary(WindowsSingleInstanceGuard),
    SecondaryNotified,
}

fn hash_data_dir(data_dir: &Path) -> String {
    let norm = data_dir
        .canonicalize()
        .unwrap_or_else(|_| data_dir.to_path_buf())
        .to_string_lossy()
        .to_lowercase();
    let digest = Sha256::digest(norm.as_bytes());
    hex::encode(&digest[..8])
}

/// Acquires a per-`UserData` named Windows Mutex before opening SQLite.
/// If another instance already owns the Mutex, sends `SHOW` over loopback IPC and returns `SecondaryNotified`.
pub fn acquire_single_instance<F>(
    data_dir: &Path,
    read_only: bool,
    on_show: F,
) -> SingleInstanceOutcome
where
    F: Fn() + Send + Sync + 'static,
{
    let id_hash = hash_data_dir(data_dir);
    let mutex_name = format!("Local\\HuaweiE173Studio_{id_hash}\0");
    let wide: Vec<u16> = mutex_name.encode_utf16().collect();

    let (handle, already_exists) = unsafe {
        let h = CreateMutexW(null_mut(), 0, wide.as_ptr());
        let err = GetLastError();
        (h, err == ERROR_ALREADY_EXISTS)
    };

    let port_file_path = data_dir.join(".instance.port");

    if already_exists {
        if !handle.is_null() {
            unsafe {
                CloseHandle(handle);
            }
        }
        notify_existing_instance(&port_file_path);
        return SingleInstanceOutcome::SecondaryNotified;
    }

    let mut saved_port_file = None;
    if let Ok(listener) = TcpListener::bind("127.0.0.1:0") {
        if let Ok(local_addr) = listener.local_addr() {
            if !read_only {
                let _ = fs::create_dir_all(data_dir);
                if fs::write(&port_file_path, local_addr.port().to_string()).is_ok() {
                    saved_port_file = Some(port_file_path);
                }
            }
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                    let mut reader = BufReader::new(stream);
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_ok() && line.trim() == "SHOW" {
                        on_show();
                    }
                }
            });
        }
    }

    SingleInstanceOutcome::Primary(WindowsSingleInstanceGuard {
        mutex_handle: handle,
        port_file: saved_port_file,
    })
}

fn notify_existing_instance(port_file: &Path) {
    let Ok(raw) = fs::read_to_string(port_file) else {
        return;
    };
    let Ok(port) = raw.trim().parse::<u16>() else {
        return;
    };
    if let Ok(mut stream) =
        TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(500))
    {
        let _ = stream.write_all(b"SHOW\n");
        let _ = stream.flush();
    }
}
