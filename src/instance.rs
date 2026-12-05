//! One Leaf at a time, like a browser: opening a PDF while Leaf runs adds a
//! tab to the running Leaf instead of starting a second app with its own
//! window.
//!
//! The first Leaf takes an exclusive lock on `instance.lock` in the settings
//! folder, listens on a localhost port, and writes the port and a random token
//! to `instance.txt`. A later Leaf finds the lock taken, sends its files (or
//! nothing, for "a new window") to that port, and exits. The system drops the
//! lock when the first Leaf exits, however it exits.
//!
//! Anything that goes wrong falls back to running on its own, as before.

use std::{
    fs::{self, File},
    hash::{BuildHasher, Hasher},
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// What the running Leaf is asked to do.
pub type Request = Vec<PathBuf>;

pub enum Instance {
    /// This is the Leaf that runs. Requests from later launches arrive here.
    Primary(flume::Receiver<Request>),
    /// Another Leaf runs and took the request: exit.
    Forwarded,
    /// No way to tell (no settings folder, say): run on our own.
    Alone,
}

const GREETING: &str = "leaf-open-1";

/// Becomes the running Leaf, or hands `paths` to the one already running.
pub fn claim(paths: &[PathBuf]) -> Instance {
    let Some(dir) = crate::settings::Settings::config_dir() else {
        return Instance::Alone;
    };
    if fs::create_dir_all(&dir).is_err() {
        return Instance::Alone;
    }
    let Ok(lock) = File::options().create(true).truncate(false).write(true).open(dir.join("instance.lock")) else {
        return Instance::Alone;
    };
    match lock.try_lock() {
        Ok(()) => match listen(&dir) {
            Some(rx) => {
                // Held until the process exits.
                std::mem::forget(lock);
                Instance::Primary(rx)
            }
            None => Instance::Alone,
        },
        Err(fs::TryLockError::WouldBlock) => {
            if forward(&dir, paths) {
                Instance::Forwarded
            } else {
                Instance::Alone
            }
        }
        Err(fs::TryLockError::Error(_)) => Instance::Alone,
    }
}

fn listen(dir: &Path) -> Option<flume::Receiver<Request>> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    let token = random_token();

    // Written whole, then renamed, so a reader never sees half of it.
    let tmp = dir.join("instance.txt.tmp");
    fs::write(&tmp, format!("{port} {token} {}\n", std::process::id())).ok()?;
    fs::rename(&tmp, dir.join("instance.txt")).ok()?;

    let (tx, rx) = flume::unbounded();
    std::thread::Builder::new()
        .name("leaf-instance".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                if let Some(request) = read_request(stream, &token)
                    && tx.send(request).is_err()
                {
                    break;
                }
            }
        })
        .ok()?;
    Some(rx)
}

/// `GREETING token`, then one path per line, then the end of the stream.
fn read_request(mut stream: TcpStream, token: &str) -> Option<Request> {
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut reader = BufReader::new(stream.try_clone().ok()?.take(1 << 20));
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    if first.trim_end() != format!("{GREETING} {token}") {
        return None;
    }
    let paths = reader.lines().map_while(Result::ok).filter(|l| !l.is_empty()).map(PathBuf::from).collect();
    stream.write_all(b"ok\n").ok()?;
    Some(paths)
}

/// Sends `paths` to the running Leaf. It may have only just taken the lock,
/// so give it a moment to start listening.
fn forward(dir: &Path, paths: &[PathBuf]) -> bool {
    let Some(lines) = paths.iter().map(|p| p.to_str()).collect::<Option<Vec<_>>>() else {
        return false;
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Some(true) = try_forward(dir, &lines) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

fn try_forward(dir: &Path, lines: &[&str]) -> Option<bool> {
    let info = fs::read_to_string(dir.join("instance.txt")).ok()?;
    let mut fields = info.split_whitespace();
    let (port, token, pid) = (fields.next()?, fields.next()?, fields.next()?);
    allow_to_come_forward(pid.parse().ok()?);
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port.parse::<u16>().ok()?));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(500)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    let mut message = format!("{GREETING} {token}\n");
    for line in lines {
        message.push_str(line);
        message.push('\n');
    }
    stream.write_all(message.as_bytes()).ok()?;
    stream.shutdown(std::net::Shutdown::Write).ok()?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply).ok()?;
    Some(reply.trim() == "ok")
}

/// Windows only lets the app the user just started bring a window to the
/// front; pass that right on to the running Leaf, which shows the file.
fn allow_to_come_forward(pid: u32) {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn AllowSetForegroundWindow(process_id: u32) -> i32;
        }
        // SAFETY: takes a plain process id; failing only means no focus.
        unsafe { AllowSetForegroundWindow(pid) };
    }
    #[cfg(not(windows))]
    let _ = pid;
}

fn random_token() -> String {
    let state = std::collections::hash_map::RandomState::new();
    (0..2)
        .map(|i| {
            let mut h = state.build_hasher();
            h.write_u64(i);
            h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
            h.write_u32(std::process::id());
            format!("{:016x}", h.finish())
        })
        .collect()
}
