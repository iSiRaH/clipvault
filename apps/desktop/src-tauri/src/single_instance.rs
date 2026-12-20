use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::AppHandle;

const SHOW_COMMAND: &[u8] = b"CLIPVAULT_SHOW\n";
const OK_RESPONSE: &[u8] = b"CLIPVAULT_OK\n";

/// Result of attempting to acquire the single-instance lock.
pub enum InstanceLock {
    /// This process is the primary instance and should continue starting.
    Primary(Option<InstanceGuard>),
    /// An existing instance was notified to show its window; this process should exit.
    Secondary,
}

/// Holds the loopback listener used to receive activation requests from secondary launches.
pub struct InstanceGuard {
    listener: TcpListener,
    port_file: PathBuf,
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.port_file);
    }
}

impl InstanceGuard {
    /// Spawns a background thread that listens for secondary-launch activation requests
    /// and brings the dashboard window to the foreground.
    pub fn spawn_listener(self, app: AppHandle) {
        let _ = std::thread::Builder::new()
            .name("clipvault-single-instance".to_string())
            .spawn(move || {
                for stream in self.listener.incoming() {
                    let Ok(mut stream) = stream else {
                        break;
                    };
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

                    let mut buf = [0u8; 32];
                    let Ok(read) = stream.read(&mut buf) else {
                        continue;
                    };
                    if buf[..read].starts_with(b"CLIPVAULT_SHOW") {
                        let _ = stream.write_all(OK_RESPONSE);
                        let _ = stream.flush();
                        if let Err(err) =
                            crate::controllers::open_dashboard_window(app.clone(), None)
                        {
                            eprintln!("[single-instance] failed to reopen dashboard: {err}");
                        }
                    }
                }
            });
    }
}

fn instance_port_file() -> PathBuf {
    let base_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .or_else(|| std::env::var_os("LOCALAPPDATA"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base_dir.join("clipvault-instance.port")
}

fn notify_existing_instance(port_file: &Path) -> bool {
    let Ok(raw_port) = std::fs::read_to_string(port_file) else {
        return false;
    };
    let Ok(port) = raw_port.trim().parse::<u16>() else {
        return false;
    };

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(250)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

    if stream.write_all(SHOW_COMMAND).is_err() || stream.flush().is_err() {
        return false;
    }

    let mut response = [0u8; 32];
    match stream.read(&mut response) {
        Ok(n) => response[..n].starts_with(b"CLIPVAULT_OK"),
        Err(_) => false,
    }
}

/// Ensures only one ClipVault instance runs per user session.
///
/// If another instance is already running, asks it to reopen its dashboard and returns
/// [`InstanceLock::Secondary`].
pub fn acquire() -> InstanceLock {
    let port_file = instance_port_file();
    if notify_existing_instance(&port_file) {
        return InstanceLock::Secondary;
    }

    let Ok(listener) = TcpListener::bind("127.0.0.1:0") else {
        return InstanceLock::Primary(None);
    };
    let Ok(local_addr) = listener.local_addr() else {
        return InstanceLock::Primary(None);
    };

    if let Err(err) = std::fs::write(&port_file, local_addr.port().to_string()) {
        eprintln!("[single-instance] failed to write port file: {err}");
        return InstanceLock::Primary(None);
    }

    InstanceLock::Primary(Some(InstanceGuard {
        listener,
        port_file,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_notify_existing_instance_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "clipvault-single-instance-test-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let port_file = dir.join("instance.port");

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        std::fs::write(&port_file, port.to_string()).expect("write port file");

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut buf = [0u8; 32];
            let n = stream.read(&mut buf).expect("read");
            assert!(buf[..n].starts_with(b"CLIPVAULT_SHOW"));
            stream.write_all(OK_RESPONSE).expect("write");
            stream.flush().expect("flush");
        });

        assert!(notify_existing_instance(&port_file));
        server.join().expect("server join");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_notify_missing_or_stale_port_file_returns_false() {
        let port_file = std::env::temp_dir().join("clipvault-nonexistent-port-file.port");
        let _ = std::fs::remove_file(&port_file);
        assert!(!notify_existing_instance(&port_file));
    }
}
