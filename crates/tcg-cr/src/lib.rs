//! The Comprehensive Rules as a queryable database.
//!
//! Two sources, kept apart:
//! - **Rule text** is derived: [`Rules::parse`] reads `docs/cr/cr.txt` on every run.
//! - **Notes** are ours: [`Notes`] in `docs/cr/annotations.json`, one per rule, each carrying the
//!   hash of the rule text it was written against ([`text_hash`]) so a CR update flags stale notes.
//!
//! Tests per rule are derived from `/// CR: …` comments ([`scan_test_citations`]).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------------------------
// Rules

/// Where a numbered entry sits in the CR's hierarchy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// `6. Spells, Abilities, and Effects`
    Chapter,
    /// `613. Interaction of Continuous Effects`
    Section,
    /// `613.6.`
    Rule,
    /// `613.8a`
    Subrule,
}

#[derive(Debug)]
pub struct Entry {
    pub id: String,
    pub kind: Kind,
    /// The text after the number. Continuation lines are appended after a newline, trimmed.
    pub text: String,
    pub examples: Vec<String>,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// Entries this one mentions (text and examples), ranges expanded, itself excluded.
    pub cites: Vec<usize>,
}

#[derive(Debug)]
pub struct GlossaryTerm {
    pub term: String,
    pub definition: String,
}

pub struct Rules {
    /// "November 6, 2026"
    pub effective: String,
    pub entries: Vec<Entry>,
    pub glossary: Vec<GlossaryTerm>,
    index: BTreeMap<String, usize>,
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid regex"))
}

/// A numbered rule or sub-rule line. The CR has a few irregular lines: `119.1d.` (stray period)
/// and `606.5` (missing period); both are accepted.
fn rule_line(line: &str) -> Option<(String, bool, String)> {
    static R: OnceLock<Regex> = OnceLock::new();
    let c = re(&R, r"^(\d{3}\.\d+)([a-z]*)\.? (.*)$").captures(line)?;
    Some((format!("{}{}", &c[1], &c[2]), !c[2].is_empty(), c[3].to_string()))
}

impl Rules {
    pub fn parse(src: &str) -> Result<Rules, String> {
        let lines: Vec<&str> = src.lines().map(|l| l.trim_end_matches('\r')).collect();
        let effective = lines
            .iter()
            .find_map(|l| l.strip_prefix("These rules are effective as of "))
            .map(|s| s.trim_end_matches('.').to_string())
            .ok_or("cr.txt: no effective date")?;
        // The contents list repeats every chapter heading, so the body starts at the second "1. ".
        let body = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.starts_with("1. "))
            .nth(1)
            .map(|(i, _)| i)
            .ok_or("cr.txt: rules body not found")?;
        let glossary = (body..lines.len()).find(|&i| lines[i] == "Glossary").ok_or("cr.txt: no glossary")?;
        let credits = (glossary..lines.len()).find(|&i| lines[i] == "Credits").unwrap_or(lines.len());

        static CHAPTER: OnceLock<Regex> = OnceLock::new();
        static SECTION: OnceLock<Regex> = OnceLock::new();
        let chapter_re = re(&CHAPTER, r"^(\d)\. (.*)$");
        let section_re = re(&SECTION, r"^(\d{3})\. (.*)$");

        let mut rules = Rules { effective, entries: Vec::new(), glossary: Vec::new(), index: BTreeMap::new() };
        let (mut chapter, mut section, mut rule) = (None, None, None);
        for line in lines[body..glossary].iter().filter(|l| !l.trim().is_empty()) {
            if let Some((id, sub, text)) = rule_line(line) {
                let at =
                    rules.add(id, if sub { Kind::Subrule } else { Kind::Rule }, text, if sub { rule } else { section });
                if !sub {
                    rule = Some(at);
                }
            } else if let Some(c) = section_re.captures(line) {
                section = Some(rules.add(c[1].to_string(), Kind::Section, c[2].to_string(), chapter));
                rule = None;
            } else if let Some(c) = chapter_re.captures(line) {
                chapter = Some(rules.add(c[1].to_string(), Kind::Chapter, c[2].to_string(), None));
                (section, rule) = (None, None);
            } else if let Some(example) = line.strip_prefix("Example: ") {
                if let Some(last) = rules.entries.last_mut() {
                    last.examples.push(example.to_string());
                }
            } else if let Some(last) = rules.entries.last_mut() {
                last.text.push('\n');
                last.text.push_str(line.trim());
            }
        }

        let mut block: Vec<&str> = Vec::new();
        for &line in lines[glossary + 1..credits].iter().chain(std::iter::once(&"")) {
            if !line.trim().is_empty() {
                block.push(line);
            } else if let Some((term, rest)) = block.split_first() {
                rules.glossary.push(GlossaryTerm { term: term.trim().to_string(), definition: rest.join("\n") });
                block.clear();
            }
        }

        for i in 0..rules.entries.len() {
            let e = &rules.entries[i];
            let all = std::iter::once(e.text.as_str())
                .chain(e.examples.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join("\n");
            rules.entries[i].cites = rules.mentions(&all).into_iter().filter(|&k| k != i).collect();
        }
        Ok(rules)
    }

    fn add(&mut self, id: String, kind: Kind, text: String, parent: Option<usize>) -> usize {
        let at = self.entries.len();
        if let Some(p) = parent {
            self.entries[p].children.push(at);
        }
        self.index.insert(id.clone(), at);
        self.entries.push(Entry {
            id,
            kind,
            text,
            examples: Vec::new(),
            parent,
            children: Vec::new(),
            cites: Vec::new(),
        });
        at
    }

    /// Look an entry up by number; a trailing period is ignored (`613.6.`).
    pub fn find(&self, id: &str) -> Option<usize> {
        self.index.get(id.trim().trim_end_matches('.')).copied()
    }

    pub fn get(&self, i: usize) -> &Entry {
        &self.entries[i]
    }

    /// Entries a text mentions, sorted and deduplicated. Ranges such as `601.2a–d` or `119.7-8`
    /// are expanded to every entry of the same kind between the ends. A bare section number
    /// counts only after "rule", "rules" or "section".
    pub fn mentions(&self, text: &str) -> Vec<usize> {
        static M: OnceLock<Regex> = OnceLock::new();
        let m = re(&M, r"\b(\d{3})(?:\.(\d+)([a-z]*))?(?:[–-](\d+|[a-z]+)\b)?");
        let mut out = Vec::new();
        for c in m.captures_iter(text) {
            let section = &c[1];
            let Some(number) = c.get(2).map(|x| x.as_str()) else {
                let before = text[..c.get(0).map_or(0, |x| x.start())].trim_end();
                if ["rule", "rules", "section"].iter().any(|w| before.ends_with(w))
                    && let Some(i) = self.find(section)
                {
                    out.push(i);
                }
                continue;
            };
            let letters = c.get(3).map_or("", |x| x.as_str());
            let Some(start) = self.find(&format!("{section}.{number}{letters}")) else { continue };
            out.push(start);
            let Some(end) = c.get(4).map(|x| x.as_str()) else { continue };
            let end_id = match (end.chars().all(|ch| ch.is_ascii_digit()), letters.is_empty()) {
                (true, true) => format!("{section}.{end}"),
                (false, false) => format!("{section}.{number}{end}"),
                _ => continue,
            };
            if let Some(stop) = self.find(&end_id) {
                let kind = self.entries[start].kind;
                out.extend((start + 1..=stop).filter(|&k| self.entries[k].kind == kind));
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The entry and everything under it, in document order.
    pub fn subtree(&self, i: usize) -> Vec<usize> {
        let mut out = vec![i];
        let mut next = 0;
        while next < out.len() {
            out.extend(self.entries[out[next]].children.iter().copied());
            next += 1;
        }
        out.sort_unstable();
        out
    }

    /// Ancestors from the chapter down, the entry itself excluded.
    pub fn ancestors(&self, i: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut at = self.entries[i].parent;
        while let Some(p) = at {
            out.push(p);
            at = self.entries[p].parent;
        }
        out.reverse();
        out
    }
}

/// FNV-1a, 64 bits, over the entry's text as stored in [`Entry::text`]; lowercase hex.
/// This is part of the annotations format: changing it makes every note stale.
pub fn text_hash(e: &Entry) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in e.text.bytes() {
        h = (h ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

// ---------------------------------------------------------------------------------------------
// Notes (docs/cr/annotations.json)

pub const STATUSES: [&str; 5] = ["needed", "implemented", "partial", "gated", "out-of-scope"];

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Note {
    pub rule: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reasoning: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub code: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub design: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default)]
    pub text_hash: String,
}

#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Notes {
    pub cr_effective: String,
    pub notes: Vec<Note>,
}

impl Notes {
    pub fn load(path: &Path) -> Result<Notes, String> {
        match std::fs::read_to_string(path) {
            Ok(s) => serde_json::from_str(&s).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Notes::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Notes are written in CR order (unknown rules last), pretty-printed, so diffs stay small.
    pub fn save(&mut self, path: &Path, rules: &Rules) -> Result<(), String> {
        self.notes.sort_by_key(|n| (rules.find(&n.rule).unwrap_or(usize::MAX), n.rule.clone()));
        let mut json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        json.push('\n');
        std::fs::write(path, json).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn get(&self, rule: &str) -> Option<&Note> {
        self.notes.iter().find(|n| n.rule == rule)
    }

    pub fn get_or_insert(&mut self, rule: &str) -> &mut Note {
        let at = match self.notes.iter().position(|n| n.rule == rule) {
            Some(at) => at,
            None => {
                self.notes.push(Note { rule: rule.to_string(), ..Note::default() });
                self.notes.len() - 1
            }
        };
        &mut self.notes[at]
    }
}

// ---------------------------------------------------------------------------------------------
// Tests per rule

/// `/// CR: 601.2a-i, 509.1b (comment)` placed on (or up to four lines above) a `fn`.
/// Returns raw citation → test names; comments in parentheses are dropped.
pub fn scan_test_citations(root: &Path) -> BTreeMap<String, Vec<String>> {
    static FN: OnceLock<Regex> = OnceLock::new();
    let fn_re = re(&FN, r"\bfn ([A-Za-z0-9_]+)");
    let mut files = Vec::new();
    collect_rs(&root.join("crates"), &mut files);
    files.sort();
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for file in files {
        let Ok(src) = std::fs::read_to_string(&file) else { continue };
        let lines: Vec<&str> = src.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let Some(list) = line.trim().strip_prefix("/// CR:") else { continue };
            let Some(name) = lines[i + 1..].iter().take(4).find_map(|l| fn_re.captures(l).map(|c| c[1].to_string()))
            else {
                continue;
            };
            for cite in list.split(',') {
                let cite = cite.split(" (").next().unwrap_or("").trim();
                if !cite.is_empty() {
                    let tests = out.entry(cite.to_string()).or_default();
                    if !tests.contains(&name) {
                        tests.push(name.clone());
                    }
                }
            }
        }
    }
    out
}

fn collect_rs(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != "target") {
                collect_rs(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Test citations resolved to entry numbers (ranges expanded). Citations that resolve to nothing
/// are kept under their raw text so `check` can report them.
pub fn tests_by_entry(rules: &Rules, raw: &BTreeMap<String, Vec<String>>) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (cite, tests) in raw {
        let hits = match rules.find(cite) {
            Some(i) => vec![i],
            None => rules.mentions(cite),
        };
        let keys: Vec<String> =
            if hits.is_empty() { vec![cite.clone()] } else { hits.iter().map(|&i| rules.get(i).id.clone()).collect() };
        for key in keys {
            let v = out.entry(key).or_default();
            for t in tests {
                if !v.contains(t) {
                    v.push(t.clone());
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Magic\n\nThese rules are effective as of November 6, 2026.\n\nContents\n1. Game Concepts\n100. General\nGlossary\nCredits\n\n\
1. Game Concepts\n\n100. General\n\n100.1. First, see rules 100.1a–b and rule 101.\n\n100.1a Sub a.\nExample: An example.\n\n\
100.1b. Stray period.\n     continued\n\n100.2 Missing period.\n\n101. Next\n\n101.1. Mentions 100.1-2.\n\n\
Glossary\n\nAbility\n1. Text.\n2. More.\n\nDies\nSee rule 100.1.\n\nCredits\n\nx\n";

    #[test]
    fn hierarchy_and_irregular_lines() {
        let r = Rules::parse(SAMPLE).unwrap();
        assert_eq!(r.effective, "November 6, 2026");
        let ids: Vec<&str> = r.entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["1", "100", "100.1", "100.1a", "100.1b", "100.2", "101", "101.1"]);
        let b = r.get(r.find("100.1b").unwrap());
        assert_eq!(b.text, "Stray period.\ncontinued");
        assert_eq!(b.parent, r.find("100.1"));
        assert_eq!(r.get(r.find("100.2").unwrap()).parent, r.find("100"));
        assert_eq!(r.get(r.find("100.1a").unwrap()).examples, ["An example."]);
        assert_eq!(r.glossary.len(), 2);
        assert_eq!(r.glossary[0].definition, "1. Text.\n2. More.");
        assert_eq!(
            r.ancestors(r.find("100.1a").unwrap()),
            [r.find("1").unwrap(), r.find("100").unwrap(), r.find("100.1").unwrap()]
        );
    }

    #[test]
    fn citations_expand_ranges() {
        let r = Rules::parse(SAMPLE).unwrap();
        let ids = |v: &[usize]| v.iter().map(|&i| r.get(i).id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids(&r.get(r.find("100.1").unwrap()).cites), ["100.1a", "100.1b", "101"]);
        assert_eq!(ids(&r.get(r.find("101.1").unwrap()).cites), ["100.1", "100.2"]);
    }

    #[test]
    fn hash_is_fnv1a_64() {
        // FNV-1a 64 reference values: "" and "a".
        let e = |t: &str| Entry {
            id: String::new(),
            kind: Kind::Rule,
            text: t.into(),
            examples: vec![],
            parent: None,
            children: vec![],
            cites: vec![],
        };
        assert_eq!(text_hash(&e("")), "cbf29ce484222325");
        assert_eq!(text_hash(&e("a")), "af63dc4c8601ec8c");
    }

    #[test]
    fn real_cr_parses() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/cr/cr.txt");
        let Ok(src) = std::fs::read_to_string(path) else { return };
        let r = Rules::parse(&src).unwrap();
        assert!(r.entries.len() > 3000);
        for id in ["613.6", "616.1f", "704.5aa", "733.4", "119.1d", "606.5", "725.1"] {
            assert!(r.find(id).is_some(), "{id}");
        }
        let cites = &r.get(r.find("603.3d").unwrap()).cites;
        assert!(cites.contains(&r.find("601.2c").unwrap()) && cites.contains(&r.find("601.2d").unwrap()));
        assert!(r.glossary.iter().any(|t| t.term == "Dies"));
    }
}
