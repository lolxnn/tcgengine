# The card language in Zed

A Zed extension for `.card` (cards, the prelude) and `.sx` (scenarios) files:

- **Highlighting**, from the card grammar (`tools/tree-sitter-card`):
  - comments (the Oracle text), strings, numbers;
  - mana (`{2}{W}`) and options (`:up-to`);
  - the forms that structure a card (`card`, `triggered`, `defverb`, …) as keywords, other forms as
    functions.
- **Brackets, indentation and an outline** of the cards and prelude definitions.
- **The language server** (`crates/tcg-lsp`):
  - the compiler's errors as you type;
  - hover with a form's shape and rule;
  - go to definition, references, completion;
  - the Oracle sentences as workspace symbols;
  - format on save (`tcg fmt`).

## Installing

1. Build the language server: `cargo build --release -p tcg-lsp` (the extension runs
   `target/release/tcg-lsp` of the project you open, or a `tcg-lsp` on the PATH).
2. In Zed: the command palette, **zed: install dev extension**, and choose this folder
   (`tools/zed-card`). Zed needs Rust through rustup; it adds the WebAssembly target itself. It
   compiles the grammar from the repository at the commit `extension.toml` names.
3. Open the repository in Zed and a `.card` file.

If something doesn't work: **zed: open log**.

## Changing it

- After changing the grammar (`grammar.js`, then `scripts/card-grammar.sh`), commit and push it,
  then put that commit in `extension.toml`'s `rev`.
- The query files are in `languages/card/`. Check one against a card with the tree-sitter CLI, from
  `tools/tree-sitter-card`:
  `tree-sitter query ../zed-card/languages/card/highlights.scm ../../cards/oracle/FILE.card`.
