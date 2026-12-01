//! The language server against the real corpus: each feature answers what the compiler and the cards say.

use serde_json::json;
use std::path::PathBuf;
use tcg_lsp::{Server, offset, position, uri_of};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn student() -> (PathBuf, String) {
    let p = root().join("cards/oracle/earthbending-student--8f8fd2ba-df0e-49bd-a916-cc4f50b9fa24.card");
    let t = std::fs::read_to_string(&p).unwrap();
    (p, t)
}

/// The byte offset of the `n`th occurrence of `needle`, plus `k`.
fn at(text: &str, needle: &str, k: usize) -> usize {
    text.find(needle).unwrap() + k
}

#[test]
fn hover_shows_the_shape_and_its_rule() {
    let s = Server::new(root());
    let (_, t) = student();
    let h = s.hover(&t, at(&t, "(earthbend t", 3)).unwrap();
    assert!(h.contains("(earthbend LAND N)") && h.contains("701.66a"), "{h}");
    let h = s.hover(&t, at(&t, "(triggered", 3)).unwrap();
    assert!(h.contains(":do-once-each-turn"), "{h}");
    // An option: its form's shape.
    let src = "(card \"T\" (types instant) (spell (destroy (permanents creature) :no-regenerate)))";
    let h = s.hover(src, at(src, ":no-regen", 2)).unwrap();
    assert!(h.contains("(destroy OBJECTS [:no-regenerate])"), "{h}");
}

#[test]
fn definition_goes_to_the_prelude_the_compiler_or_the_binding() {
    let s = Server::new(root());
    let (p, t) = student();
    let d = s.definition(&t, &p, at(&t, "(earthbend t", 3));
    assert_eq!(d.len(), 1);
    assert!(d[0].path.ends_with("cards/prelude.card"));
    let line = std::fs::read_to_string(root().join("cards/prelude.card"))
        .unwrap()
        .lines()
        .nth(d[0].range[0] as usize)
        .unwrap()
        .to_string();
    assert!(line.starts_with("(defverb earthbend"), "{line}");
    let d = s.definition(&t, &p, at(&t, "(enters x", 3));
    assert!(d.iter().any(|l| l.path.ends_with("compile/patterns.rs")), "{d:?}");
    // `t` in `(earthbend t 2)`: the target slot that binds it.
    let d = s.definition(&t, &p, at(&t, "(earthbend t", 11));
    let target = position(&t, at(&t, "(target t", 8));
    assert_eq!((d[0].range[0], d[0].range[1]), target, "{d:?}");
}

#[test]
fn references_are_every_use_in_the_corpus() {
    let mut s = Server::new(root());
    let (_, t) = student();
    let r = s.references(&t, at(&t, "(earthbend t", 3));
    assert!(r.len() >= 2 && r.iter().any(|l| l.path.to_string_lossy().contains("earthbending-student")), "{r:?}");
    let r = s.references(&t, at(&t, "(enters x", 3));
    assert!(r.len() > 1000, "{} uses of enters", r.len());
}

#[test]
fn completion_offers_forms_and_options() {
    let s = Server::new(root());
    let src = "(card \"T\" (types instant) (spell (earthb";
    let c = s.completion(src, src.len());
    assert!(c.iter().any(|x| x["label"] == "earthbend"), "{c:?}");
    let src = "(card \"T\" (types instant) (spell (destroy x :no";
    let c = s.completion(src, src.len());
    assert!(c.iter().any(|x| x["label"] == ":no-regenerate"), "{c:?}");
}

#[test]
fn symbols_name_cards_abilities_and_sentences() {
    let mut s = Server::new(root());
    let (_, t) = student();
    let d = s.document_symbols(&t);
    assert_eq!(d[0]["name"], "Earthbending Student");
    let kids: Vec<&str> = d[0]["children"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert!(kids.contains(&"When this creature enters, earthbend 2."), "{kids:?}");
    let w = s.workspace_symbols("earthbend 2");
    assert!(w.iter().any(|x| x["containerName"] == "Earthbending Student"), "{w:?}");
    let w = s.workspace_symbols("deals 3 damage to any target");
    assert!(w.len() > 20, "{} sentences", w.len());
    // No sentence has every word: the nearest ones, marked, the same words said of another effect first
    // (the conversion agent's query of 2026-12-01: Terrasymbiosis says it with "draw that many cards").
    let w = s.workspace_symbols("whenever you put one or more +1/+1 counters on a creature create that many tokens");
    assert!(!w.is_empty() && w.iter().all(|x| x["name"].as_str().unwrap().starts_with("(near) ")), "{w:?}");
    assert!(w.iter().any(|x| x["containerName"] == "Terrasymbiosis"), "{w:?}");
    // A whole Oracle sentence, punctuation and all, finds the cards that say it (the batch agents of
    // 2026-12-01 had to cut such queries down to a few words).
    let w = s
        .workspace_symbols("When this creature enters, earthbend 2. (Target land you control becomes a 0/0 creature.)");
    assert!(w.iter().any(|x| x["containerName"] == "Earthbending Student"), "{w:?}");
    // Plurals fold: "creatures" finds "creature"; a word matches a whole word, the last one its start.
    let w = s.workspace_symbols("other creatures you control get +1/+1");
    assert!(w.len() > 20 && !w[0]["name"].as_str().unwrap().starts_with("(near)"), "{} results", w.len());
    let w = s.workspace_symbols("whenever you scr");
    assert!(w.iter().any(|x| x["name"].as_str().unwrap().to_lowercase().contains("scry")), "prefix");
    // A card's reminder text isn't its sentence: battle cry's "(Whenever this creature attacks, each other
    // attacking creature gets +1/+0 …)" made eight keyword cards exact matches for an attack trigger
    // (2026-12-01). They may come back as near matches by "Battle cry", never as exact ones.
    let w = s.workspace_symbols("Whenever this creature attacks, it gets +1/+0 until end of turn.");
    assert!(
        !w.iter().any(|x| {
            let n = x["name"].as_str().unwrap();
            n.starts_with("Battle cry") && !n.starts_with("(near)")
        }),
        "{w:?}"
    );
    // Nothing near: one line that says so, not an empty list.
    let w = s.workspace_symbols("zyxxy quuxwhorl blorft");
    assert!(w[0]["name"].as_str().unwrap().starts_with("(none)"), "{w:?}");
    assert_eq!(
        tcg_lsp::words("Creatures' abilities, the creature's {2}{W}"),
        ["creature", "abilitie", "creature", "{2}{w}"]
    );
}

#[test]
fn diagnostics_are_the_compilers_errors() {
    let mut s = Server::new(root());
    let uri = uri_of(&root().join("cards/oracle/test.card"));
    let src = "(card \"T\" (types instant) (spell (destroy (permanents creature) :no-regenrate)))";
    let d = s.diagnostics(&uri, src);
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0]["message"].as_str().unwrap().contains("did you mean :no-regenerate?"));
    let (_, t) = student();
    assert!(s.diagnostics(&uri, &t).is_empty());
}

#[test]
fn positions_count_utf16_units() {
    let t = "(card \"Sméagol\"\n  (pt 1 1))";
    let i = t.find("(pt").unwrap();
    assert_eq!(position(t, i), (1, 2));
    let j = t.find("gol").unwrap();
    // `é` is two bytes and one UTF-16 unit: `g` is the 12th character, column 11.
    assert_eq!(position(t, j), (0, 11));
    assert_eq!(offset(t, 0, 11), j);
}

#[test]
fn the_protocol_answers_initialize_and_publishes_diagnostics() {
    let mut s = Server::new(PathBuf::from("/"));
    let init =
        s.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"rootUri": uri_of(&root())}}));
    assert_eq!(init[0]["result"]["capabilities"]["hoverProvider"], true);
    let uri = uri_of(&root().join("cards/oracle/x.card"));
    let out = s.handle(&json!({"jsonrpc": "2.0", "method": "textDocument/didOpen",
        "params": {"textDocument": {"uri": uri, "languageId": "card", "version": 1, "text": "(card \"X\" (pt 1 1 1))"}}}));
    assert_eq!(out[0]["method"], "textDocument/publishDiagnostics");
    assert!(out[0]["params"]["diagnostics"][0]["message"].as_str().unwrap().contains("pt takes 2 arguments"));
    let h = s.handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/hover",
        "params": {"textDocument": {"uri": uri}, "position": {"line": 0, "character": 11}}}));
    assert!(h[0]["result"]["contents"]["value"].as_str().unwrap().contains("(pt"), "{h:?}");
    // Formatting: one edit with the canonical layout.
    s.handle(&json!({"jsonrpc": "2.0", "method": "textDocument/didChange",
        "params": {"textDocument": {"uri": uri}, "contentChanges": [{"text": "(card \"X\"   (types creature) (pt 1 1))"}]}}));
    let f = s.handle(&json!({"jsonrpc": "2.0", "id": 3, "method": "textDocument/formatting",
        "params": {"textDocument": {"uri": uri}, "options": {"tabSize": 2, "insertSpaces": true}}}));
    assert_eq!(f[0]["result"][0]["newText"], "(card \"X\"\n  (types creature)\n  (pt 1 1))\n");
}
