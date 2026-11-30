//! `tcg-lsp`: the card language server over stdio (JSON-RPC with `Content-Length` framing). Logs go
//! to stderr: stdout is the protocol only.

use std::io::{BufRead, Read, Write};

fn main() {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let stdout = std::io::stdout();
    let mut server = tcg_lsp::Server::new(std::env::current_dir().unwrap_or_default());
    loop {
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
