//! Credential prompts through the UI. Git runs this same executable as
//! `GIT_ASKPASS`; in that mode it forwards the prompt over a loopback socket to
//! the running app, which asks the user and sends the answer back. Nothing is stored.

use std::collections::HashMap;
use std::ffi::OsString;
use std::hash::{BuildHasher, RandomState};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

const PORT_VAR: &str = "GITSAURO_ASKPASS_PORT";
const TOKEN_VAR: &str = "GITSAURO_ASKPASS_TOKEN";

/// Pending prompts waiting for the user's answer (`None` = cancelled).
#[derive(Default, Clone)]
pub struct Pending(Arc<Mutex<HashMap<u64, Sender<Option<String>>>>>);

impl Pending {
    /// Delivers the answer to prompt `id`; unknown ids are ignored.
    pub fn reply(&self, id: u64, answer: Option<String>) {
        if let Some(tx) = self.0.lock().ok().and_then(|mut m| m.remove(&id)) {
            let _ = tx.send(answer);
        }
    }
}

#[derive(Serialize, Clone)]
struct Prompt {
    id: u64,
    prompt: String,
}

fn token() -> String {
    // RandomState is seeded from the OS RNG; two draws give 128 bits.
    let (a, b) = (
        RandomState::new().hash_one(1u8),
        RandomState::new().hash_one(2u8),
    );
    format!("{a:016x}{b:016x}")
}

/// Starts the prompt server and points git's askpass variables at this executable.
pub fn start(app: AppHandle, pending: Pending) -> std::io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    let token = token();
    let exe = std::env::current_exe()?;
    crate::git::runner::set_askpass_env(vec![
        ("GIT_ASKPASS".into(), exe.clone().into()),
        // OpenSSH >= 8.4: passphrases and host-key questions go through the UI too.
        ("SSH_ASKPASS".into(), exe.into()),
        ("SSH_ASKPASS_REQUIRE".into(), "force".into()),
        (PORT_VAR.into(), OsString::from(port.to_string())),
        (TOKEN_VAR.into(), OsString::from(&token)),
    ]);
    let next = Arc::new(AtomicU64::new(1));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (app, pending, token, next) =
                (app.clone(), pending.clone(), token.clone(), next.clone());
            std::thread::spawn(move || {
                let _ = serve(stream, &app, &pending, &token, &next);
            });
        }
    });
    Ok(())
}

/// One request: "<token>\n<prompt>" → "<answer>" (or the connection closes on cancel).
fn serve(
    stream: TcpStream,
    app: &AppHandle,
    pending: &Pending,
    token: &str,
    next: &AtomicU64,
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut got = String::new();
    reader.read_line(&mut got)?;
    if got.trim_end() != token {
        return Ok(());
    }
    let mut prompt = String::new();
    reader.take(4096).read_to_string(&mut prompt)?;
    let id = next.fetch_add(1, Ordering::SeqCst);
    let (tx, rx) = channel();
    pending
        .0
        .lock()
        .map_err(|_| std::io::Error::other("lock"))?
        .insert(id, tx);
    let _ = app.emit(
        "askpass",
        Prompt {
            id,
            prompt: prompt.trim().to_string(),
        },
    );
    if let Ok(Some(answer)) = rx.recv() {
        (&stream).write_all(answer.as_bytes())?;
    }
    Ok(())
}

/// Askpass mode: returns the process exit code, or `None` when not launched as a helper.
pub fn helper_main() -> Option<i32> {
    let port = std::env::var(PORT_VAR).ok()?;
    let token = std::env::var(TOKEN_VAR).ok()?;
    let prompt = std::env::args().nth(1).unwrap_or_default();
    let ask = || -> std::io::Result<String> {
        let mut s = TcpStream::connect((
            "127.0.0.1",
            port.parse::<u16>().map_err(std::io::Error::other)?,
        ))?;
        s.write_all(format!("{token}\n{prompt}").as_bytes())?;
        s.shutdown(std::net::Shutdown::Write)?;
        let mut answer = String::new();
        s.read_to_string(&mut answer)?;
        Ok(answer)
    };
    Some(match ask() {
        Ok(a) if !a.is_empty() => {
            println!("{a}");
            0
        }
        _ => 1, // cancelled: git aborts the operation
    })
}
