//! The card language's Zed extension: runs the language server (`crates/tcg-lsp`). It is the
//! `tcg-lsp` on the PATH if there is one, else the project's own build,
//! `target/release/tcg-lsp` (`cargo build --release -p tcg-lsp`).

use zed_extension_api::{self as zed, LanguageServerId, Result};

struct CardExtension;

impl zed::Extension for CardExtension {
    fn new() -> Self {
        CardExtension
    }

    fn language_server_command(&mut self, _id: &LanguageServerId, worktree: &zed::Worktree) -> Result<zed::Command> {
        let command = worktree
            .which("tcg-lsp")
            .unwrap_or_else(|| format!("{}/target/release/tcg-lsp", worktree.root_path()));
        Ok(zed::Command { command, args: Vec::new(), env: Vec::new() })
    }
}

zed::register_extension!(CardExtension);
