//! Two modes, both reading the project's own crates (throwaway, read-only):
//!
//!   readiness-extract pairs ROOT [N]   one JSON line per card file (the first N, evenly spaced): its hash and, per
//!                                      face, the comments with what they lead (`tcg_lang::attach`) and the ability
//!                                      forms, each with its tokens (binding names renamed v1, v2, …) and the hash of
//!                                      its normalized IR
//!   readiness-extract norm ROOT        JSON lines {"id", "header", "form"} on stdin -> {"id", "ir"|"err"}
//!
//! A binding name is found exactly, not guessed: an atom whose renaming everywhere in the form leaves the
//! compiled IR the same (bindings are positional in the IR).

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tcg_ir::stable::{card_hash, hex};
use tcg_ir::{Ability, normal};
use tcg_lang::{Owner, Prelude, Sx, attach, compile_source, load_prelude, read_with_comments};

/// Card fields: not abilities (compile/mod.rs, the card's arms).
const FIELDS: [&str; 9] =
    ["oracle-id", "layout", "cost", "supertypes", "types", "subtypes", "colors", "pt", "loyalty"];
/// Forms holding a face's or a level's own forms.
const CONTAINERS: [&str; 5] = ["back-face", "half", "adventure", "prepare-spell", "class-level"];

fn ir(header: &str, form: &str, p: &Prelude) -> Result<String, String> {
    let src = format!("(card \"Probe\" {header}\n{form}\n)");
    let defs = compile_source(&src, p).map_err(|e| e.first().map_or(String::new(), |e| e.message.clone()))?;
    let c = normal::card(defs.first().ok_or("no card")?);
    Ok(format!("{:?} {:?} {:?}", c.abilities, c.bestow, c.prototype))
}

fn h64(s: &str) -> String {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// The leaves of a form with their spans, and the parentheses, in order.
fn tokens<'a>(x: &'a Sx, src: &'a str, out: &mut Vec<&'a str>) {
    match x {
        Sx::List(items, _) => {
            out.push("(");
            items.iter().for_each(|i| tokens(i, src, out));
            out.push(")");
        }
        _ => {
            let s = x.span();
            out.push(&src[s.start as usize..s.end as usize]);
        }
    }
}

fn join(t: &[String]) -> String {
    t.join(" ").replace("( ", "(").replace(" )", ")")
}

/// The tokens with every binding name renamed in order of appearance.
fn renamed(header: &str, toks: &[String], base: &str, p: &Prelude) -> Vec<String> {
    let mut seen: Vec<&String> = Vec::new();
    let mut names: Vec<&String> = Vec::new();
    for t in toks {
        let symbol = t.starts_with(|c: char| c.is_ascii_lowercase()) && !seen.contains(&t);
        if symbol {
            seen.push(t);
            let other: Vec<String> = toks.iter().map(|u| if u == t { "zzprobe".into() } else { u.clone() }).collect();
            if ir(header, &join(&other), p).is_ok_and(|i| i == base) {
                names.push(t);
            }
        }
    }
    toks.iter()
        .map(|t| names.iter().position(|n| *n == t).map_or(t.clone(), |i| format!("v{}", i + 1)))
        .collect()
}

struct Face<'a> {
    name: String,
    header: String,
    forms: Vec<(&'a Sx, bool)>, // an ability form; whether it is a container's own head
}

fn faces<'a>(card: &'a Sx, src: &str, outer: &str, out: &mut Vec<Face<'a>>) {
    let items = card.list().unwrap_or(&[]);
    let name = items.iter().find_map(|i| if let Sx::Str(s, _) = i { Some(s.clone()) } else { None }).unwrap_or_default();
    let text = |x: &Sx| src[x.span().start as usize..x.span().end as usize].to_string();
    let level = card.head() == Some("class-level");
    let header = if level {
        outer.to_string()
    } else {
        items
            .iter()
            .filter(|i| i.head().is_some_and(|h| FIELDS.contains(&h) && h != "oracle-id" && h != "layout"))
            .map(text)
            .collect::<Vec<_>>()
            .join(" ")
    };
    let at = out.len();
    out.push(Face { name, header: header.clone(), forms: Vec::new() });
    for i in items.iter().skip(1) {
        let Some(h) = i.head() else { continue };
        if CONTAINERS.contains(&h) {
            if h == "class-level" {
                out[at].forms.push((i, true));
            }
            faces(i, src, &header, out);
        } else if !(FIELDS.contains(&h)) {
            out[at].forms.push((i, false));
        }
    }
}

fn card(path: &Path, p: &Prelude, kw: &[(String, Vec<Ability>)]) -> Value {
    let stem = path.file_stem().unwrap().to_string_lossy().to_string();
    let src = std::fs::read_to_string(path).unwrap();
    let defs = match compile_source(&src, p) {
        Ok(d) => d,
        Err(e) => return json!({"stem": stem, "error": format!("{e:?}")}),
    };
    let (forms, comments) = read_with_comments(&src).unwrap();
    let owners = attach(&src, &forms, &comments);
    let mut fs = Vec::new();
    for f in &forms {
        faces(f, &src, "", &mut fs);
    }
    let faces_json: Vec<Value> = fs
        .iter()
        .map(|f| {
            let forms: Vec<Value> = f
                .forms
                .iter()
                .map(|(x, container)| {
                    let s = x.span();
                    let mut t = Vec::new();
                    if *container {
                        t = vec!["(", "class-level", ")"];
                    } else {
                        tokens(x, &src, &mut t);
                    }
                    let toks: Vec<String> = t.iter().map(|s| s.to_string()).collect();
                    let (alpha, hash, err) = if *container {
                        (toks.clone(), String::new(), None)
                    } else {
                        match ir(&f.header, &join(&toks), p) {
                            Ok(i) => (renamed(&f.header, &toks, &i, p), h64(&i), None),
                            Err(e) => (toks.clone(), String::new(), Some(e)),
                        }
                    };
                    json!({"start": s.start, "end": s.end, "head": x.head(), "container": container,
                           "src": join(&toks), "toks": alpha, "ir": hash, "err": err})
                })
                .collect();
            json!({"name": f.name, "header": f.header, "forms": forms})
        })
        .collect();
    let cs: Vec<Value> = comments
        .iter()
        .zip(&owners)
        .map(|(c, o)| {
            let (k, s) = match o {
                Owner::Leads(s) => ("leads", s.start),
                Owner::Trails(s) => ("trails", s.end),
                Owner::End => ("end", 0),
            };
            json!({"text": c.text, "at": c.span.start, "owner": k, "to": s})
        })
        .collect();
    json!({"stem": stem, "hash": hex(card_hash(&defs, kw)), "comments": cs, "faces": faces_json})
}

fn parallel<T: Sync>(items: &[T], f: impl Fn(&T) -> Value + Sync) {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
    let out: Vec<Vec<String>> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..n)
            .map(|k| {
                let f = &f;
                s.spawn(move || items.iter().skip(k).step_by(n).map(|x| f(x).to_string()).collect::<Vec<_>>())
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut w = std::io::BufWriter::new(std::io::stdout().lock());
    for i in 0..items.len() {
        writeln!(w, "{}", out[i % n][i / n]).unwrap();
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let root = PathBuf::from(&a[2]);
    let p = load_prelude(&std::fs::read_to_string(root.join("cards/prelude.card")).unwrap()).unwrap();
    if a[1] == "pairs" {
        let kw = p.keywords().unwrap();
        let mut files: Vec<PathBuf> = std::fs::read_dir(root.join("cards/oracle"))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "card"))
            .collect();
        files.sort();
        if let Some(n) = a.get(3).and_then(|n| n.parse::<usize>().ok()) {
            let step = (files.len() / n).max(1);
            files = files.into_iter().step_by(step).take(n).collect();
        }
        parallel(&files, |f| card(f, &p, &kw));
    } else {
        let lines: Vec<Value> =
            std::io::stdin().lock().lines().map(|l| serde_json::from_str(&l.unwrap()).unwrap()).collect();
        parallel(&lines, |v| match ir(v["header"].as_str().unwrap(), v["form"].as_str().unwrap(), &p) {
            Ok(i) => json!({"id": v["id"], "ir": h64(&i)}),
            Err(e) => json!({"id": v["id"], "err": e}),
        });
    }
}
