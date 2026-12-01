//! `tcg-lsp`: the card language server over stdio (JSON-RPC with `Content-Length` framing). Logs go
//! to stderr: stdout is the protocol only.
//!
//! A rebuilt binary takes over by itself: before reading each message the server checks whether its
//! executable has changed since it started, and if so replaces itself with the new one (`exec`, the
//! same process and pipes, the project's root passed on as `--root`). Clients keep the process they
//! started, so without this an agent kept talking to an old build (2026-12-01: a whole batch ran
//! without the sentence search's near matches, built an hour before).

use std::io::{BufRead, Read, Write};

/// When the executable at `path` was last modified.
fn modified(path: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // `--root DIR`: the project, when this process took over from an older build after `initialize`.
    let root = args
        .iter()
        .position(|a| a == "--root")
        .and_then(|i| args.get(i + 1))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
    // `--nearest`: no protocol. Each line of stdin an Oracle sentence; for each, one line out: `exact`,
    // `near` or `none`, then up to three cards that say it (tab-separated). For drafts' TODO lines.
    if args.iter().any(|a| a == "--nearest") {
        let mut server = tcg_lsp::Server::new(root);
        let mut out = std::io::stdout().lock();
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let mut cards: Vec<&str> = Vec::new();
            let w = server.workspace_symbols(&line);
            let mut kind = "none";
            for x in w.iter().filter(|x| x["kind"] == 15) {
                let name = x["name"].as_str().unwrap_or("");
                if name.starts_with("(none)") {
                    break;
                }
                if cards.is_empty() {
                    kind = if name.starts_with("(near) ") { "near" } else { "exact" };
                }
                let c = x["containerName"].as_str().unwrap_or("");
                if !cards.contains(&c) {
                    cards.push(c);
                }
                if cards.len() == 3 {
                    break;
                }
            }
            let _ = writeln!(out, "{kind}\t{}", cards.join("\t"));
        }
        return;
    }
    let exe = std::env::current_exe().ok();
    let mut started = exe.as_deref().and_then(modified);
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let stdout = std::io::stdout();
    let mut server = tcg_lsp::Server::new(root);
    loop {
        // A newer build: take over with it, between two messages.
        if let (Some(exe), Some(s)) = (&exe, started)
            && let Some(m) = modified(exe).filter(|m| *m > s)
        {
            reexec(exe, server.root());
            // (Still here: it couldn't. Don't try again for this build.)
            started = Some(m);
        }
        // Headers, up to a blank line.
        let mut length = None;
        loop {
            let mut line = String::new();
            match input.read_line(&mut line) {
                Ok(0) => return,
                Ok(_) => {}
                Err(e) => {
                    eprintln!("tcg-lsp: reading stdin: {e}");
                    return;
                }
            }
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some(n) = line.strip_prefix("Content-Length:") {
                length = n.trim().parse::<usize>().ok();
            }
        }
        let Some(n) = length else { continue };
        let mut body = vec![0u8; n];
        if input.read_exact(&mut body).is_err() {
            return;
        }
        let Ok(msg) = serde_json::from_slice::<serde_json::Value>(&body) else {
            eprintln!("tcg-lsp: a message that isn't JSON");
            continue;
        };
        if msg["method"] == "exit" {
            return;
        }
        let mut out = stdout.lock();
        for m in server.handle(&msg) {
            let text = m.to_string();
            let _ = write!(out, "Content-Length: {}\r\n\r\n{text}", text.len());
        }
        let _ = out.flush();
    }
}

/// Replace this process with the executable at `exe` (Unix), the root passed on. If it can't, keep
/// going with this build.
#[cfg(unix)]
fn reexec(exe: &std::path::Path, root: &std::path::Path) {
    use std::os::unix::process::CommandExt;
    eprintln!("tcg-lsp: a newer build at {}: taking over with it", exe.display());
    let e = std::process::Command::new(exe).arg("--root").arg(root).exec();
    eprintln!("tcg-lsp: couldn't start the newer build ({e}); going on with this one");
}

#[cfg(not(unix))]
fn reexec(_exe: &std::path::Path, _root: &std::path::Path) {}
