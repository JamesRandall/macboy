//! An assembler for the SM83: enough for patching a program as it runs, and
//! for writing whole ones. It's in the manner of RGBDS, which is what most
//! people who write for this machine know: sections, `.local` names, `[hl+]`,
//! `ldh`, macros with `\1`, and pixels after a backtick.
//!
//! What it makes of a source file is a cartridge. `Start` is where it begins,
//! unless the program puts something of its own at $0100; and it fills in the
//! header, but for the logo a real console looks for, which is Nintendo's.

use crate::expr::{self, Scope};
use crate::isa;
use crate::{names, place};
use std::cell::Cell;
use std::collections::HashMap;
use std::path::Path;

pub struct Line {
    pub address: u32,
    pub bytes: Vec<u8>,
    pub source: String,
    pub file: usize,
    pub line: u32,
}

#[derive(Default)]
pub struct Program {
    pub lines: Vec<Line>,
    /// Name, value, and whether it's somewhere rather than a number.
    pub labels: Vec<(String, u32, bool)>,
    pub files: Vec<String>,
    pub title: String,
    /// What goes in the header: whether it's for colour, which cartridge, how much memory, and whether it knows of the Super Game Boy.
    colour: u8,
    cartridge: u8,
    saves: u8,
    sgb: bool,
}

/// Which of the machine's memories a section's for: its name, where that is, and its banks.
struct Region {
    name: &'static str,
    from: u32,
    to: u32,
    banks: (u16, u16),
    rom: bool,
}
const NOWHERE: &str = "It has to be in a section: put “SECTION \"Main\", ROM0” before it.";
const REGIONS: [Region; 8] = [
    Region { name: "rom0", from: 0, to: 0x4000, banks: (0, 0), rom: true },
    Region { name: "romx", from: 0x4000, to: 0x8000, banks: (1, 511), rom: true },
    Region { name: "vram", from: 0x8000, to: 0xA000, banks: (0, 1), rom: false },
    Region { name: "sram", from: 0xA000, to: 0xC000, banks: (0, 15), rom: false },
    Region { name: "wram0", from: 0xC000, to: 0xD000, banks: (0, 0), rom: false },
    Region { name: "wramx", from: 0xD000, to: 0xE000, banks: (1, 7), rom: false },
    Region { name: "oam", from: 0xFE00, to: 0xFEA0, banks: (0, 0), rom: false },
    Region { name: "hram", from: 0xFF80, to: 0xFFFF, banks: (0, 0), rom: false },
];

#[derive(Clone)]
struct Section {
    name: String,
    region: usize,
    /// Where it's been told to go, if it has.
    at: Option<u32>,
    bank: Option<u16>,
    align: u32,
    size: u32,
}

struct Names<'a> {
    labels: &'a HashMap<String, (u32, bool)>,
    outside: &'a dyn Scope,
    at: u32,
    scope: &'a str,
    index: Option<u32>,
    arguments: usize,
    /// The bank the last name was in: a name's worth just its sixteen bits, as RGBDS has it.
    bank: Cell<u16>,
    /// Names that aren't known yet are let by.
    lenient: bool,
}
impl Names<'_> {
    fn give(&self, v: u32) -> Option<i64> {
        if !place::is(v) {
            return Some(v as i64);
        }
        self.bank.set(place::bank(v));
        Some(place::logical(v) as i64)
    }
}
impl Scope for Names<'_> {
    fn name(&self, n: &str) -> Option<i64> {
        match (n, self.index) {
            ("pc", _) => return self.give(self.at),
            ("i", Some(i)) => return Some(i as i64),
            ("_NARG", _) => return Some(self.arguments as i64),
            _ => {}
        }
        // (Just as it's written; or if there's nothing that is, never mind its capitals.)
        let l = key(self.scope, n);
        if let Some(v) = self.labels.get(&l).or_else(|| self.labels.iter().filter(|x| x.0.eq_ignore_ascii_case(&l)).min_by_key(|x| x.0).map(|x| x.1)) {
            return if v.1 { self.give(v.0) } else { Some(v.0 as i32 as i64) };
        }
        // (Not registers: `a` and `hl` are never what's meant.)
        if n.len() > 2 {
            if let Some(v) = self.outside.name(n) {
                return self.give(v as u32);
            }
        }
        if let Some(v) = names::address(n) {
            return self.give(place::new(0, v));
        }
        if let Some(v) = names::constant(n) {
            return Some(v as i64);
        }
        self.lenient.then_some(place::logical(self.at) as i64)
    }
    fn read(&self, a: u32, n: u32) -> u32 {
        self.outside.read(a, n)
    }
    fn part(&self, f: &str, v: i64) -> Option<i64> {
        Some(match f {
            "low" => v & 0xFF,
            "high" => v >> 8 & 0xFF,
            _ if place::is(v as u32) => place::bank(v as u32) as i64,
            _ => self.bank.get() as i64,
        })
    }
}
/// A name as it's kept: ones that start with a dot belong to the last that didn't.
fn key(scope: &str, n: &str) -> String {
    if n.starts_with('.') { format!("{scope}{n}") } else { n.into() }
}
fn is_name(n: &str) -> bool {
    let n = n.strip_prefix('.').unwrap_or(n);
    n.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && n.chars().all(|c| c.is_ascii_alphanumeric() || "_.#@".contains(c))
}

/// A line of source, and where it's from.
#[derive(Clone)]
struct Source {
    file: usize,
    line: u32,
    text: String,
    /// What was in the file it brings in; or why it can't be.
    data: Option<Result<Vec<u8>, String>>,
}

struct Pass<'a> {
    out: Program,
    labels: HashMap<String, (u32, bool)>,
    order: Vec<String>,
    strings: HashMap<String, String>,
    outside: &'a dyn Scope,
    /// Every section there's been, and where the last time through says each is to go.
    sections: Vec<Section>,
    starts: &'a [u32],
    /// Which it's in; and which it's to run in, if it's to be moved there first.
    section: Option<usize>,
    load: Option<usize>,
    stack: Vec<(Option<usize>, Option<usize>)>,
    patch: bool,
    lenient: bool,
    scope: String,
    rows: Vec<Vec<u8>>,
    /// Which of a table's being worked out.
    index: Option<u32>,
    arguments: usize,
    macros: HashMap<String, Vec<Source>>,
    expansions: u32,
    counter: u32,
    /// Names that are only a colon.
    anonymous: u32,
}

/// Splits at commas that aren't inside anything.
fn split(s: &str) -> Vec<&str> {
    let (mut out, mut depth, mut quote, mut from) = (vec![], 0, None, 0);
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"') => quote = Some(c),
            (None, '\'') if s[i + 1..].contains('\'') => quote = Some(c),
            (None, '(' | '[' | '{') => depth += 1,
            (None, ')' | ']' | '}') => depth -= 1,
            (None, ',') if depth == 0 => {
                out.push(s[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    if !s[from..].trim().is_empty() || !out.is_empty() {
        out.push(s[from..].trim());
    }
    out
}
fn uncomment(l: &str) -> &str {
    let mut quote = None;
    for (i, c) in l.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"') => quote = Some(c),
            (None, '\'') if l[i + 1..].contains('\'') => quote = Some(c),
            (None, ';') => return &l[..i],
            _ => {}
        }
    }
    l
}
fn first_word(t: &str) -> (&str, &str) {
    t.split_once(char::is_whitespace).map_or((t, ""), |(a, b)| (a, b.trim()))
}
fn quoted(s: &str) -> Option<String> {
    let s = s.trim().strip_prefix('"')?.strip_suffix('"')?;
    Some(s.replace("\\n", "\n").replace("\\\"", "\"").replace("\\\\", "\\"))
}

/// The instructions called that.
fn called(n: &str) -> &'static [usize] {
    static T: std::sync::OnceLock<HashMap<&'static str, Vec<usize>>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut m: HashMap<&str, Vec<usize>> = HashMap::new();
        isa::table().iter().enumerate().filter(|o| !o.1.name.is_empty()).for_each(|(i, o)| m.entry(o.name).or_default().push(i));
        m
    }).get(n).map_or(&[], |v| &v[..])
}

impl Pass<'_> {
    fn start_of(&self, n: usize) -> u32 {
        let s = &self.sections[n];
        let r = &REGIONS[s.region];
        self.starts.get(n).copied().unwrap_or(place::new(s.bank.unwrap_or(r.banks.0), s.at.unwrap_or(r.from) as u16))
    }
    /// Where the next thing goes: or if it's to be moved before it runs, where that'll be.
    fn here(&self) -> u32 {
        self.load.or(self.section).map_or(place::new(0, 0), |n| crate::disasm::along(self.start_of(n), self.sections[n].size as u16))
    }

    fn eval(&self, e: &str) -> Result<i64, String> {
        self.eval_with_bank(e).map(|v| v.0)
    }
    /// And the bank that the last name in it's in.
    fn eval_with_bank(&self, e: &str) -> Result<(i64, u16), String> {
        let mut e = std::borrow::Cow::from(e.trim());
        // `:+` and `:-` are the next and last names that are only a colon.
        if e.len() > 1 && e.starts_with(':') && (e[1..].bytes().all(|c| c == b'+') || e[1..].bytes().all(|c| c == b'-')) {
            let n = e.len() as u32 - 1;
            let n = if e.ends_with('+') { self.anonymous + n } else { (self.anonymous + 1).wrapping_sub(n) };
            e = format!("__{n}").into();
        }
        // Pixels, four colours of them: a bit of each in either byte.
        while let Some(at) = e.find('`') {
            let digits: String = e[at + 1..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '.').collect();
            let (l, h) = row(&digits).map(|r| planes(&r)).ok_or("Pixels are eight digits, from 0 to 3.")?;
            e = format!("{}${:04X}{}", &e[..at], (h as u32) << 8 | l as u32, &e[at + 1 + digits.len()..]).into();
        }
        // (Whether there's anything of a name: by now, not by the end.)
        while let Some(at) = e.to_ascii_lowercase().find("def(") {
            let end = at + e[at..].find(')').ok_or("There’s a “)” missing.")?;
            let k = key(&self.scope, e[at + 4..end].trim());
            let yes = self.order.contains(&k) || self.strings.contains_key(&k);
            e = format!("{}{}{}", &e[..at], yes as u8, &e[end + 1..]).into();
        }
        let n = Names { labels: &self.labels, outside: self.outside, at: self.here(), scope: &self.scope, index: self.index, arguments: self.arguments, bank: Cell::new(place::bank(self.here())), lenient: self.lenient };
        let v = expr::eval(&e, &n)?;
        // (An address with its bank written out.)
        Ok(if v > 0 && place::is(v as u32) { (place::logical(v as u32) as i64, place::bank(v as u32)) } else { (v, n.bank.get()) })
    }
    fn byte(&self, v: i64) -> Result<u8, String> {
        // (Sums come out as 32 bits, whatever their sign.)
        let v = if v > i32::MAX as i64 { v as u32 as i32 as i64 } else { v };
        if self.lenient || (-128..256).contains(&v) { Ok(v as u8) } else { Err(format!("{v} doesn’t fit in a byte.")) }
    }
    fn word(&self, v: i64) -> Result<[u8; 2], String> {
        let v = if v > i32::MAX as i64 { v as u32 as i32 as i64 } else { v };
        if self.lenient || (-0x8000..0x1_0000).contains(&v) { Ok((v as u16).to_le_bytes()) } else { Err(format!("{v} doesn’t fit in two bytes.")) }
    }

    fn label(&mut self, n: &str, v: u32, place: bool, again: bool) -> Result<(), String> {
        if !is_name(n) || !n.starts_with('.') && called(&n.to_lowercase()).len() > 0 {
            return Err(format!("“{n}” won’t do as a name."));
        }
        let local = n.contains('.');
        let key = key(&self.scope, n);
        if !local && place && !n.starts_with("__") {
            self.scope = n.into();
        }
        if self.order.contains(&key) {
            if !again {
                return Err(format!("“{n}” is there twice."));
            }
        } else {
            self.order.push(key.clone());
        }
        self.labels.insert(key, (v, place));
        Ok(())
    }

    /// Puts some bytes where it's got to.
    fn put(&mut self, bytes: Vec<u8>, l: &Source, source: &str) -> Result<(), String> {
        let n = self.section.ok_or(NOWHERE)?;
        let r = &REGIONS[self.sections[n].region];
        if !r.rom && !self.patch && bytes.iter().any(|b| *b != 0) {
            return Err("That’s memory, which has nothing in it when a program starts: put it in ROM0 or ROMX.".into());
        }
        let from = crate::disasm::along(self.start_of(n), self.sections[n].size as u16);
        for n in self.load.into_iter().chain([n]) {
            let to = self.sections[n].size + bytes.len() as u32;
            let r = &REGIONS[self.sections[n].region];
            if !self.patch && place::logical(self.start_of(n)) as u32 + to > r.to && !self.lenient {
                return Err(format!("“{}” has gone past the end of {}.", self.sections[n].name, r.name.to_uppercase()));
            }
            self.sections[n].size = to;
        }
        if r.rom || self.patch {
            self.out.lines.push(Line { address: from, bytes, source: source.trim().into(), file: l.file, line: l.line });
        }
        Ok(())
    }

    /// Goes through some lines, leaving out what it's told to.
    fn run(&mut self, lines: &[Source], depth: u32) -> Result<(), String> {
        if depth > 40 {
            return Err(self.wrong(&lines[0], "A macro uses itself.".into()));
        }
        // Each “if” it's in: whether it's being taken, and whether any part of it has been.
        let mut taken: Vec<(bool, bool)> = vec![];
        let mut n = 0;
        while n < lines.len() {
            let l = &lines[n];
            n += 1;
            let text = uncomment(&l.text);
            let (word, rest) = first_word(text.trim());
            let w = word.to_lowercase();
            let live = taken.iter().all(|t| t.0);
            let missing = |w: &str| format!("There’s no “IF” for this “{w}”.");
            match w.as_str() {
                "if" => {
                    let yes = live && self.eval(rest).map_err(|e| self.wrong(l, e))? != 0;
                    taken.push((yes, yes));
                    continue;
                }
                "elif" => {
                    let (_, done) = taken.pop().ok_or_else(|| self.wrong(l, missing("ELIF")))?;
                    let yes = !done && taken.iter().all(|t| t.0) && self.eval(rest).map_err(|e| self.wrong(l, e))? != 0;
                    taken.push((yes, done || yes));
                    continue;
                }
                "else" => {
                    let (_, done) = taken.pop().ok_or_else(|| self.wrong(l, missing("ELSE")))?;
                    taken.push((!done, true));
                    continue;
                }
                "endc" => {
                    taken.pop().ok_or_else(|| self.wrong(l, missing("ENDC")))?;
                    continue;
                }
                _ => {}
            }
            // A macro, whichever way round it's said; or something to do over and over.
            let named = rest.to_lowercase();
            if matches!(w.as_str(), "macro" | "rept" | "for") || named == "macro" {
                let from = n;
                let mut nested = 0;
                while let Some(l) = lines.get(n) {
                    let t = uncomment(&l.text).trim().to_lowercase();
                    let mut words = t.split_whitespace();
                    let (a, b) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
                    if matches!(a, "macro" | "rept" | "for") || b == "macro" {
                        nested += 1;
                    } else if a == "endm" || a == "endr" {
                        if nested == 0 {
                            break;
                        }
                        nested -= 1;
                    }
                    n += 1;
                }
                if n == lines.len() {
                    return Err(self.wrong(l, "This never ends: there’s an “ENDM” or “ENDR” missing.".into()));
                }
                let body = &lines[from..n];
                n += 1;
                if live {
                    self.block(l, &w, word, rest, body, depth)?;
                }
                continue;
            }
            if live {
                self.line(l, text, depth).map_err(|e| self.wrong(l, e))?;
            }
        }
        if !taken.is_empty() {
            return Err(self.wrong(lines.last().unwrap(), "There’s an “ENDC” missing.".into()));
        }
        Ok(())
    }
    fn block(&mut self, l: &Source, w: &str, word: &str, rest: &str, body: &[Source], depth: u32) -> Result<(), String> {
        let sum = |s: &Self, e: &str| s.eval(e).map(|v| v as i32 as i64).map_err(|e| s.wrong(l, e));
        match w {
            "rept" => {
                let times = sum(self, rest)?.clamp(0, 0x1_0000);
                for _ in 0..times {
                    self.expansions += 1;
                    let id = format!("_{}", self.expansions);
                    let copy: Vec<Source> = body.iter().map(|b| Source { text: b.text.replace("\\@", &id), ..b.clone() }).collect();
                    self.run(&copy, depth + 1)?;
                }
            }
            // FOR name, [from,] to [, step]
            "for" => {
                let p = split(rest);
                let (from, to, step) = match p[..] {
                    [_, to] => (0, sum(self, to)?, 1),
                    [_, from, to] => (sum(self, from)?, sum(self, to)?, 1),
                    [_, from, to, step] => (sum(self, from)?, sum(self, to)?, sum(self, step)?),
                    _ => return Err(self.wrong(l, "It needs a name, and how far to count.".into())),
                };
                let (mut v, mut done) = (from, 0);
                while step != 0 && (if step > 0 { v < to } else { v > to }) && done < 0x1_0000 {
                    self.label(p[0], v as u32, false, true).map_err(|e| self.wrong(l, e))?;
                    self.expansions += 1;
                    let id = format!("_{}", self.expansions);
                    let copy: Vec<Source> = body.iter().map(|b| Source { text: b.text.replace("\\@", &id), ..b.clone() }).collect();
                    self.run(&copy, depth + 1)?;
                    v += step;
                    done += 1;
                }
            }
            _ => {
                let name = if w == "macro" { rest } else { word.trim_end_matches(':') };
                self.macros.insert(name.to_lowercase(), body.to_vec());
            }
        }
        Ok(())
    }

    /// Says where something's wrong, once.
    fn wrong(&self, l: &Source, e: String) -> String {
        if e.starts_with("Line ") || e.contains(", line ") || self.patch && l.line == 1 {
            return e;
        }
        match l.file {
            0 => format!("Line {}: {e}", l.line),
            f => format!("{}, line {}: {e}", self.out.files[f].rsplit('/').next().unwrap(), l.line),
        }
    }

    fn line(&mut self, l: &Source, text: &str, depth: u32) -> Result<(), String> {
        // Names that stand for some text.
        let swapped;
        let mut rest = text.trim();
        if !self.strings.is_empty() && !rest.to_lowercase().starts_with("def ") {
            swapped = self.swap(rest);
            rest = &swapped;
        }
        if rest.is_empty() {
            return Ok(());
        }
        if !self.rows.is_empty() && !first_word(rest).0.eq_ignore_ascii_case("tile") {
            let b = self.pictures()?;
            self.put(b, &Source { line: 0, ..l.clone() }, "")?;
        }
        // A name: with a colon or two, or a dot before it.
        if let Some(r) = rest.strip_prefix(':').filter(|r| r.is_empty() || r.starts_with(char::is_whitespace)) {
            self.anonymous += 1;
            let n = format!("__{}", self.anonymous);
            self.label(&n, self.here(), true, false)?;
            rest = r.trim();
        } else {
            let end = rest.find(|c: char| c.is_whitespace() || c == ':').unwrap_or(rest.len());
            let (word, after) = rest.split_at(end);
            if after.starts_with(':') || word.starts_with('.') {
                if self.section.is_none() && !self.patch {
                    return Err(NOWHERE.into());
                }
                self.label(word, self.here(), true, false)?;
                rest = after.trim_start_matches(':').trim();
            }
        }
        // (`::` between instructions puts more than one on a line.)
        let whole = rest;
        for part in rest.split("::") {
            self.statement(l, part.trim(), whole, depth)?;
        }
        Ok(())
    }
    fn swap(&self, t: &str) -> String {
        let (mut out, mut word, mut quote) = (String::new(), String::new(), false);
        for c in t.chars().chain(['\0']) {
            if !quote && (c.is_ascii_alphanumeric() || c == '_') {
                word.push(c);
                continue;
            }
            out += self.strings.get(&word).unwrap_or(&word);
            word.clear();
            quote ^= c == '"';
            if c != '\0' {
                out.push(c);
            }
        }
        out
    }

    fn statement(&mut self, l: &Source, rest: &str, source: &str, depth: u32) -> Result<(), String> {
        if rest.is_empty() {
            return Ok(());
        }
        let (word, args) = first_word(rest);
        let w = word.to_lowercase();
        if let Some(body) = self.macros.get(&w).cloned() {
            let args = split(args);
            self.expansions += 1;
            let id = format!("_{}", self.expansions);
            let lines: Vec<Source> = body.iter().map(|b| {
                let mut t = b.text.replace("\\@", &id).replace("\\#", &args.join(", "));
                for i in 0..9 {
                    t = t.replace(&format!("\\{}", i + 1), args.get(i).unwrap_or(&""));
                }
                // (It's this line that a debugger should stop at.)
                Source { file: l.file, line: l.line, text: t, data: b.data.clone() }
            }).collect();
            let was = std::mem::replace(&mut self.arguments, args.len());
            let r = if lines.is_empty() { Ok(()) } else { self.run(&lines, depth + 1) };
            self.arguments = was;
            return r;
        }
        if let Some(b) = self.directive(&w, args, l)? {
            return if b.is_empty() { Ok(()) } else { self.put(b, l, source) };
        }
        let b = self.instruction(&w, args)?;
        self.put(b, l, source)
    }

    /// SECTION "name", TYPE[address], BANK[n], ALIGN[bits]
    fn section(&mut self, rest: &str) -> Result<usize, String> {
        let (more, rest) = match first_word(rest) { (w, r) if w.eq_ignore_ascii_case("fragment") => (true, r), _ => (false, rest) };
        let p = split(rest);
        let name = p.first().and_then(|n| quoted(n)).ok_or("A section has a name, in quotes.")?;
        let part = |s: &str| -> (String, Option<String>) {
            match s.split_once('[') { Some((a, b)) => (a.trim().to_lowercase(), Some(b.trim_end().trim_end_matches(']').into())), None => (s.trim().to_lowercase(), None) }
        };
        let (kind, at) = part(p.get(1).ok_or("Which memory’s it for? ROM0, ROMX, WRAM0, HRAM…")?);
        let region = REGIONS.iter().position(|r| r.name == kind).ok_or(format!("“{}” isn’t one of its memories: they’re {}.", p[1], REGIONS.map(|r| r.name.to_uppercase()).join(", ")))?;
        let r = &REGIONS[region];
        let mut s = Section { name, region, at: None, bank: None, align: 1, size: 0 };
        if let Some(a) = at {
            let a = self.eval(&a)? as u32;
            if !(r.from..r.to).contains(&a) {
                return Err(format!("${a:04X} isn’t in {}, which is from ${:04X} to ${:04X}.", r.name.to_uppercase(), r.from, r.to - 1));
            }
            s.at = Some(a);
        }
        for x in &p[2..] {
            match part(x) {
                (k, Some(v)) if k == "bank" => {
                    let v = self.eval(&v)?;
                    if !(r.banks.0 as i64..=r.banks.1 as i64).contains(&v) {
                        return Err(format!("{}’s banks go from {} to {}.", r.name.to_uppercase(), r.banks.0, r.banks.1));
                    }
                    s.bank = Some(v as u16);
                }
                (k, Some(v)) if k == "align" => s.align = 1 << self.eval(split(&v)[0])?.clamp(0, 14),
                _ => return Err(format!("“{x}” doesn’t say anything about a section: it’s BANK[…] or ALIGN[…].")),
            }
        }
        if let Some(n) = self.sections.iter().position(|x| x.name == s.name) {
            return if more { Ok(n) } else { Err(format!("There’s already a section called “{}”.", s.name)) };
        }
        self.sections.push(s);
        Ok(self.sections.len() - 1)
    }

    /// Nothing if it isn't one.
    fn directive(&mut self, w: &str, rest: &str, l: &Source) -> Result<Option<Vec<u8>>, String> {
        let args = split(rest);
        let one = || -> Result<&str, String> { if args.len() == 1 { Ok(args[0]) } else { Err(format!("“{}” needs one thing after it.", w.to_uppercase())) } };
        Ok(Some(match w {
            "section" if self.patch => return Err("There are no sections in a patch: it goes where it’s put.".into()),
            "section" => {
                let n = self.section(rest)?;
                (self.section, self.load) = (Some(n), None);
                vec![]
            }
            // Code that'll be moved somewhere else before it runs.
            "load" => {
                if self.section.is_none_or(|n| !REGIONS[self.sections[n].region].rom) {
                    return Err("It has to be in ROM0 or ROMX, to be moved from there.".into());
                }
                self.load = Some(self.section(rest)?);
                vec![]
            }
            "endl" => { self.load = None; vec![] }
            "ends" | "endsection" => { (self.section, self.load) = (None, None); vec![] }
            "pushs" => { self.stack.push((self.section, self.load)); vec![] }
            "pops" => { (self.section, self.load) = self.stack.pop().ok_or("There’s no “PUSHS” for this “POPS”.")?; vec![] }
            "def" | "redef" => {
                let end = rest.find(|c: char| c.is_whitespace() || c == '=').ok_or("Def what?")?;
                let (name, x) = (&rest[..end], rest[end..].trim());
                let (how, x) = match x.strip_prefix('=') { Some(x) => ("=", x.trim()), None => first_word(x) };
                let v = match how.to_lowercase().as_str() {
                    "equ" | "=" => self.eval(x)?,
                    "equs" => {
                        self.strings.insert(name.into(), quoted(x).ok_or("It needs some text, in quotes.")?);
                        return Ok(Some(vec![]));
                    }
                    k @ ("rb" | "rw" | "rl") => {
                        let n = if x.is_empty() { 1 } else { self.eval(x)? };
                        let v = self.counter;
                        self.counter += n as u32 * match k { "rb" => 1, "rw" => 2, _ => 4 };
                        v as i64
                    }
                    _ => return Err(format!("“{how}” doesn’t say what “{name}” is: it’s EQU, =, RB or RW.")),
                };
                self.label(name, v as u32, false, how == "=" || w == "redef")?;
                vec![]
            }
            "rsreset" => { self.counter = 0; vec![] }
            "rsset" => { self.counter = self.eval(one()?)? as u32; vec![] }
            // For the header.
            "title" => { self.out.title = quoted(rest).unwrap_or(rest.into()); vec![] }
            "colour" | "color" => { self.out.colour = match rest.to_lowercase().as_str() { "only" => 0xC0, "no" => 0, _ => 0x80 }; vec![] }
            "cartridge" => { self.out.cartridge = self.eval(args.first().ok_or("Which?")?).and_then(|v| self.byte(v))?; vec![] }
            "saves" => {
                let v = self.eval(one()?)?;
                self.out.saves = [0, 2, 8, 32, 128, 64].iter().position(|k| *k == v).ok_or("Cartridges have 2, 8, 32, 64 or 128K of memory.")? as u8;
                vec![]
            }
            "supergameboy" => { self.out.sgb = true; vec![] }
            "export" | "global" | "opt" | "purge" | "print" | "println" | "warn" | "charmap" | "newcharmap" | "setcharmap" | "pusho" | "popo" => vec![],
            "assert" | "static_assert" => {
                let args = if args.first().is_some_and(|a| ["fatal", "fail", "warn"].iter().any(|w| a.eq_ignore_ascii_case(w))) { &args[1..] } else { &args[..] };
                if self.eval(args.first().ok_or("That what?")?)? == 0 && !self.lenient {
                    return Err(args.get(1).and_then(|m| quoted(m)).unwrap_or("That isn’t so.".into()));
                }
                vec![]
            }
            "fail" => return Err(quoted(rest).unwrap_or("It says to stop here.".into())),
            "include" | "incbin" => {
                let all = match &l.data {
                    Some(Ok(d)) => d.clone(),
                    Some(Err(e)) => return Err(e.clone()),
                    None => return Err("Only a file can bring in another.".into()),
                };
                let from = args.get(1).map_or(Ok(0), |a| self.eval(a))?.max(0) as usize;
                let n = args.get(2).map_or(Ok(i64::MAX), |a| self.eval(a))?.max(0) as usize;
                all.into_iter().skip(from).take(n).collect()
            }
            "db" | "dw" | "dl" => {
                let mut out = vec![];
                // (With nothing after it, it's room for one.)
                if args.is_empty() {
                    out.extend(vec![0; match w { "db" => 1, "dw" => 2, _ => 4 }]);
                }
                for a in args {
                    if let Some(s) = quoted(a).filter(|s| w == "db" || s.len() > 1) {
                        out.extend(s.bytes().flat_map(|b| { let n = match w { "db" => 1, "dw" => 2, _ => 4 }; (b as u32).to_le_bytes().into_iter().take(n) }));
                        continue;
                    }
                    let v = self.eval(a)?;
                    match w {
                        "db" => out.push(self.byte(v)?),
                        "dw" => out.extend(self.word(v)?),
                        _ => out.extend((v as u32).to_le_bytes()),
                    }
                }
                out
            }
            "ds" => {
                let first = args.first().ok_or("How many?")?;
                let n = match first.to_lowercase().strip_prefix("align[").and_then(|a| a.strip_suffix(']')) {
                    Some(a) => { let n = 1i64 << self.eval(split(a)[0])?.clamp(0, 14); -(place::logical(self.here()) as i64) & (n - 1) }
                    None => self.eval(first)? as i32 as i64,
                };
                if !(0..=0x4000).contains(&n) {
                    if self.lenient {
                        return Ok(Some(vec![]));
                    }
                    return Err(if n < 0 { "It’s already past there.".into() } else { "That’s too many.".into() });
                }
                let mut with = vec![];
                for a in &args[1..] {
                    let v = self.eval(a)?;
                    with.push(self.byte(v)?);
                }
                (0..n as usize).map(|i| if with.is_empty() { 0 } else { with[i % with.len()] }).collect()
            }
            "align" => {
                let n = 1u32 << self.eval(split(rest).first().ok_or("To how many bits?")?)?.clamp(0, 14);
                vec![0; ((n - place::logical(self.here()) as u32 % n) % n) as usize]
            }
            // tabw COUNT, SOMETHING: that many, of an expression with `i` in it.
            "tabb" | "tabw" => {
                if args.len() != 2 {
                    return Err("It needs how many, and what, with “i” in it.".into());
                }
                let n = self.eval(args[0])?.clamp(0, 0x4000) as u32;
                let mut out = vec![];
                for i in 0..n {
                    self.index = Some(i);
                    let v = self.eval(args[1]);
                    self.index = None;
                    out.extend(&v?.to_le_bytes()[..if w == "tabb" { 1 } else { 2 }]);
                }
                out
            }
            // $RRGGBB, as nearly as fifteen bits will do.
            "rgb" => {
                let mut out = vec![];
                for a in args {
                    let v = self.eval(a)?;
                    out.extend(((v >> 19 & 31 | (v >> 11 & 31) << 5 | (v >> 3 & 31) << 10) as u16).to_le_bytes());
                }
                out
            }
            // sine COUNT, SIZE [, MIDDLE]: once round, as bytes; or as words.
            "sine" | "sinew" => {
                if args.len() < 2 {
                    return Err("It needs how many, and how big.".into());
                }
                let (n, size) = (self.eval(args[0])?.clamp(1, 4096), self.eval(args[1])? as f64);
                let middle = args.get(2).map_or(Ok(0), |a| self.eval(a))?;
                (0..n).flat_map(|i| {
                    let v = (((i as f64 / n as f64) * std::f64::consts::TAU).sin() * size).round() as i64 + middle;
                    v.to_le_bytes()[..if w == "sine" { 1 } else { 2 }].to_vec()
                }).collect()
            }
            // notes FIRST, COUNT: what to put in a channel's frequency for each, where 69 is the A above middle C.
            "notes" => {
                if args.len() != 2 {
                    return Err("It needs the first note, and how many.".into());
                }
                let (first, n) = (self.eval(args[0])?, self.eval(args[1])?.clamp(0, 128));
                (0..n).flat_map(|i| {
                    let hz = 440.0 * ((first + i - 69) as f64 / 12.0).exp2();
                    ((2048.0 - 131_072.0 / hz).round().clamp(0.0, 2047.0) as u16).to_le_bytes()
                }).collect()
            }
            // Rows of pixels, a digit each: collected until there's something else.
            "tile" => {
                let r = row(rest.trim_matches(['"', '`'])).ok_or("Pixels are digits from 0 to 3, or dots.")?;
                if r.is_empty() || r.len() % 8 != 0 {
                    return Err("A row’s 8 pixels, or a multiple of it.".into());
                }
                self.rows.push(r);
                vec![]
            }
            "endm" | "endr" | "shift" => return Err(format!("There’s nothing for this “{}”.", w.to_uppercase())),
            _ => return Ok(None),
        }))
    }

    /// The rows so far, as tiles: along, then down.
    fn pictures(&mut self) -> Result<Vec<u8>, String> {
        let rows = std::mem::take(&mut self.rows);
        let wide = rows[0].len();
        if rows.len() % 8 != 0 || rows.iter().any(|r| r.len() != wide) {
            return Err("The rows of pixels before this aren’t in eights, or aren’t all as long.".into());
        }
        Ok(rows.chunks(8).flat_map(|b| (0..wide / 8).flat_map(move |t| b.iter().flat_map(move |r| { let (l, h) = planes(&r[t * 8..t * 8 + 8]); [l, h] }))).collect())
    }

    fn instruction(&mut self, name: &str, args: &str) -> Result<Vec<u8>, String> {
        let name = if name == "ldio" { "ldh" } else { name };
        let ops = called(name);
        if ops.is_empty() {
            return Err(format!("There’s no “{name}” instruction."));
        }
        let wrong = || format!("“{name}” can’t be used like that.");
        // Tidied, for looking at: no spaces, and one way of writing each thing.
        let mut parts: Vec<(String, String)> = split(args).iter().map(|a| {
            let t: String = a.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
            let t = match t.as_str() { "[hli]" => "[hl+]", "[hld]" => "[hl-]", "[$ff00+c]" => "[c]", _ => &t }.to_string();
            (t, a.to_string())
        }).collect();
        let name = match (name, parts.first(), parts.get(1)) {
            ("ld", Some(a), Some(b)) if a.0 == "[c]" || b.0 == "[c]" => "ldh",
            _ => name,
        };
        if name == "jp" && parts.len() == 1 && parts[0].0 == "[hl]" {
            parts[0].0 = "hl".into();
        }
        // (The accumulator needn't be said.)
        if parts.len() == 1 && matches!(name, "add" | "adc" | "sub" | "sbc" | "and" | "xor" | "or" | "cp") {
            parts.insert(0, ("a".into(), "a".into()));
        }
        if parts.is_empty() && name == "stop" {
            return Ok(vec![0x10, 0]);
        }
        let here = place::logical(self.here());
        const FIXED: [&str; 21] = ["a", "b", "c", "d", "e", "h", "l", "af", "bc", "de", "hl", "sp", "nz", "z", "nc", "[hl]", "[hl+]", "[hl-]", "[bc]", "[de]", "[c]"];
        'next: for &op in called(name) {
            let i = &isa::table()[op];
            if i.args.len() != parts.len() {
                continue;
            }
            let mut out = if op < 256 { vec![op as u8] } else { vec![isa::PREFIX, op as u8] };
            for (p, (t, whole)) in i.args.iter().zip(&parts) {
                let register = FIXED.contains(&t.as_str()) || t.starts_with("sp+") || t.starts_with("sp-");
                let bracketed = t.starts_with('[') && t.ends_with(']');
                let inner = || whole.trim().trim_start_matches('[').trim_end_matches(']');
                match *p {
                    "n8" if !register && !bracketed => out.push(self.byte(self.eval(whole)?)?),
                    "n16" | "a16" if !register && !bracketed => out.extend(self.word(self.eval(whole)?)?),
                    "[a16]" if !register && bracketed => out.extend(self.word(self.eval(inner())?)?),
                    "[a8]" if !register && bracketed => {
                        let v = self.eval(inner())?;
                        if !self.lenient && !(0..0x100).contains(&v) && v & 0xFF00 != 0xFF00 {
                            return Err(format!("${v:04X} isn’t anywhere LDH can reach: that’s from $FF00 to $FFFF."));
                        }
                        out.push(v as u8);
                    }
                    "e8" if !register && !bracketed => {
                        let to = self.eval(whole)?;
                        let off = (to as u16).wrapping_sub(here.wrapping_add(2)) as i16;
                        if !self.lenient && !(-128..128).contains(&off) {
                            return Err(format!("It’s too far for JR: {off} bytes. JP goes anywhere."));
                        }
                        out.push(off as u8);
                    }
                    "r8" if !register && !bracketed => {
                        let v = self.eval(whole)? as i32;
                        if !self.lenient && !(-128..128).contains(&v) {
                            return Err(format!("{v} is too much: it’s from -128 to 127."));
                        }
                        out.push(v as u8);
                    }
                    "sp+r8" if t.starts_with("sp+") || t.starts_with("sp-") => {
                        let v = self.eval(&format!("0{}", whole.trim()[2..].trim()))? as i32;
                        if !self.lenient && !(-128..128).contains(&v) {
                            return Err(format!("{v} is too much: it’s from -128 to 127."));
                        }
                        out.push(v as u8);
                    }
                    // Which bit, or where RST goes.
                    k if k.starts_with(|c: char| c.is_ascii_digit() || c == '$') => {
                        if register || self.eval(whole)? != expr::eval(k, &expr::Nothing)? {
                            continue 'next;
                        }
                    }
                    k if k == t && !matches!(k, "n8" | "n16" | "a16" | "e8" | "r8") => {}
                    _ => continue 'next,
                }
            }
            return Ok(out);
        }
        Err(wrong())
    }
}

fn row(s: &str) -> Option<Vec<u8>> {
    s.chars().map(|c| if c == '.' { Some(0) } else { c.to_digit(4).map(|d| d as u8) }).collect()
}
fn planes(r: &[u8]) -> (u8, u8) {
    r.iter().fold((0, 0), |(l, h), c| (l << 1 | c & 1, h << 1 | c >> 1))
}

/// Reads a file's lines, and those of whatever it includes.
fn gather(p: &Path, files: &mut Vec<String>, out: &mut Vec<Source>, depth: u32) -> Result<(), String> {
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if depth > 8 {
        return Err(format!("“{}” includes itself.", name(p)));
    }
    let b = std::fs::read(p).map_err(|e| format!("“{}” can’t be read: {e}.", name(p)))?;
    let file = files.len();
    files.push(p.to_string_lossy().into());
    for (i, l) in String::from_utf8_lossy(&b).lines().enumerate() {
        let mut t = uncomment(l).trim();
        // (There might be a name before it.)
        if let Some((a, b)) = t.split_once(char::is_whitespace).filter(|x| x.0.ends_with(':') || x.0.starts_with('.')) {
            t = if a.is_empty() { t } else { b.trim() };
        }
        let (word, rest) = first_word(t);
        let other = p.parent().unwrap_or(Path::new("")).join(split(rest).first().unwrap_or(&"").trim_matches('"'));
        let mut s = Source { file, line: i as u32 + 1, text: l.into(), data: None };
        match word.to_lowercase().as_str() {
            "include" if other.exists() => {
                gather(&other, files, out, depth + 1)?;
                continue;
            }
            // (Its names are known here anyway.)
            "include" if name(&other).eq_ignore_ascii_case("hardware.inc") => continue,
            "include" | "incbin" => s.data = Some(std::fs::read(&other).map_err(|e| format!("“{}” can’t be read: {e}.", name(&other)))),
            _ => {}
        }
        out.push(s);
    }
    Ok(())
}

/// Assembles a whole program.
pub fn assemble_file(p: &Path, outside: &dyn Scope) -> Result<Program, String> {
    let (mut files, mut lines) = (vec![], vec![]);
    gather(p, &mut files, &mut lines, 0)?;
    passes(&lines, files, 0, false, outside)
}

/// Assembles some source. `patch` is that it's a few instructions for an address, and not a program.
pub fn assemble(source: &str, file: &str, at: u32, patch: bool, outside: &dyn Scope) -> Result<Program, String> {
    let lines: Vec<Source> = source.lines().enumerate().map(|(i, l)| Source { file: 0, line: i as u32 + 1, text: l.into(), data: None }).collect();
    passes(&lines, vec![file.into()], at, patch, outside)
}

fn passes(source: &[Source], files: Vec<String>, at: u32, patch: bool, outside: &dyn Scope) -> Result<Program, String> {
    let mut labels = HashMap::new();
    let mut starts: Vec<u32> = if patch { vec![if place::is(at) { at } else { place::new(0, at as u16) }] } else { vec![] };
    let mut last = 0;
    // (Until it's settled nothing's where it'll be: so only the last time through can say that anything's too far.)
    let mut lenient = true;
    for n in 0..20 {
        let before = labels.clone();
        let sections = if patch { vec![Section { name: String::new(), region: 0, at: None, bank: None, align: 1, size: 0 }] } else { vec![] };
        let mut s = Pass {
            out: Program { files: files.clone(), ..Program::default() }, labels, order: vec![], strings: HashMap::new(), outside, sections, starts: &starts, section: patch.then_some(0), load: None, stack: vec![],
            patch, lenient, scope: String::new(), rows: vec![], index: None, arguments: 0, macros: HashMap::new(), expansions: 0, counter: 0, anonymous: 0,
        };
        s.run(source, 0)?;
        if !s.rows.is_empty() {
            let b = s.pictures()?;
            s.put(b, &Source { file: 0, line: 0, text: String::new(), data: None }, "")?;
        }
        let end = s.sections.iter().map(|x| x.size).sum::<u32>();
        let order = std::mem::take(&mut s.order);
        let mut out = s.out;
        labels = s.labels;
        let sections = s.sections;
        let next = if patch { starts.clone() } else { lay_out(&sections)? };
        let settled = n > 0 && labels == before && end == last && next == starts;
        last = end;
        starts = next;
        if settled && lenient {
            lenient = false;
        } else if settled {
            out.labels = order.into_iter().filter(|o| !o.starts_with("__")).map(|o| { let (v, place) = labels[&o]; (o, v, place) }).collect();
            return Ok(out);
        }
    }
    Err("It never settles: something’s size depends on where it is, and where it is on its size.".into())
}

/// Finds room for every section: those that say where they go first, then the rest as they come.
fn lay_out(all: &[Section]) -> Result<Vec<u32>, String> {
    let mut used: Vec<(u16, u32, u32, usize)> = vec![];
    let mut out = vec![0; all.len()];
    let kind = |s: &Section| match (s.at, s.bank, s.align) { (Some(_), Some(_), _) => 0, (Some(_), ..) => 1, (_, Some(_), _) => 2, (.., a) if a > 1 => 3, _ => 4 };
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by_key(|n| kind(&all[*n]));
    for n in order {
        let s = &all[n];
        let r = &REGIONS[s.region];
        let banks = s.bank.map_or(r.banks.0..=r.banks.1, |b| b..=b);
        let free = |b: u16, at: u32, used: &[(u16, u32, u32, usize)]| at + s.size <= r.to && !used.iter().any(|u| u.0 == b && at < u.2 && u.1 < at + s.size);
        let mut found = None;
        'banks: for b in banks {
            if let Some(at) = s.at {
                if free(b, at, &used) {
                    found = Some((b, at));
                    break;
                }
                continue;
            }
            // (What's before $0150 is where interrupts go and the header is, so it's used last, and that never.)
            let from = if s.region == 0 { 0x150 } else { r.from };
            let mut at = vec![from];
            at.extend(used.iter().filter(|u| u.0 == b && u.2 >= from && u.2 < r.to).map(|u| u.2));
            at.sort();
            for at in at.into_iter().map(|a| a.next_multiple_of(s.align)) {
                if free(b, at, &used) {
                    found = Some((b, at));
                    break 'banks;
                }
            }
            if s.region == 0 {
                found = (0x68..0x100).map(|a| (b, a)).find(|(b, a)| a % s.align == 0 && a + s.size <= 0x100 && free(*b, *a, &used));
            }
        }
        let Some((b, at)) = found else {
            let clash = s.at.and_then(|at| used.iter().find(|u| at < u.2 && u.1 < at + s.size)).map_or(String::new(), |u| format!(" “{}” is there.", all[u.3].name));
            return Err(format!("There’s no room in {} for “{}”.{clash}", r.name.to_uppercase(), s.name));
        };
        if s.size > 0 {
            used.push((b, at, at + s.size, n));
        }
        out[n] = place::new(b, at as u16);
    }
    Ok(out)
}

impl Program {
    pub fn label(&self, n: &str) -> Option<u32> {
        self.labels.iter().find(|l| l.0 == n).or_else(|| self.labels.iter().find(|l| l.0.eq_ignore_ascii_case(n))).map(|l| l.1)
    }

    /// Makes a cartridge of it.
    pub fn rom(&self) -> Result<Vec<u8>, String> {
        let mut rom = vec![0u8; 0x8000];
        let mut used = vec![false; 0x150];
        for l in &self.lines {
            let at = (place::bank(l.address) as usize) << 14 | place::logical(l.address) as usize & 0x3FFF;
            let end = at + l.bytes.len();
            if end > rom.len() {
                rom.resize(end.next_power_of_two(), 0);
            }
            rom[at..end].copy_from_slice(&l.bytes);
            (at..end.min(0x150)).for_each(|i| used[i] = true);
        }
        if !used[0x100] {
            let start = self.label("Start").ok_or("There’s no “Start” in it, to say where it begins.")?;
            if place::bank(start) > 1 || place::logical(start) >= 0x8000 {
                return Err(format!("“Start” is at {}: it has to be in ROM0, or bank 1.", place::text(start)));
            }
            let a = place::logical(start).to_le_bytes();
            rom[0x100..0x104].copy_from_slice(&[0, 0xC3, a[0], a[1]]);
        }
        let mut header = |at: usize, v: u8| if !used[at] { rom[at] = v };
        self.title.bytes().take(15).enumerate().for_each(|(i, b)| header(0x134 + i, b.to_ascii_uppercase()));
        header(0x143, self.colour);
        header(0x146, if self.sgb { 3 } else { 0 });
        header(0x147, self.cartridge);
        header(0x149, self.saves);
        header(0x14A, 1);
        header(0x14B, 0x33);
        if self.cartridge == 0 && !used[0x147] && rom.len() > 0x8000 {
            // (More than 32K needs something to switch it.)
            rom[0x147] = 0x19;
        }
        rom[0x148] = (rom.len() >> 15).trailing_zeros() as u8;
        rom[0x14D] = rom[0x134..0x14D].iter().fold(0u8, |s, b| s.wrapping_sub(*b).wrapping_sub(1));
        (rom[0x14E], rom[0x14F]) = (0, 0);
        let sum = rom.iter().fold(0u16, |s, b| s.wrapping_add(*b as u16));
        rom[0x14E..0x150].copy_from_slice(&sum.to_be_bytes());
        Ok(rom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disasm;
    use crate::expr::Nothing;

    #[test]
    fn everything_there_and_back() {
        // Every instruction, taken apart and put together again.
        let at = place::new(5, 0x4000);
        for op in 0..512usize {
            for second in [0x34u8, 0x10, 0x80, 0xFE] {
                let bytes = if op < 256 { [op as u8, second, 0x92] } else { [0xCB, op as u8, 0] };
                let i = disasm::disassemble(at, &|a| place::new(1, a), &|a| bytes[(a as usize & 0x3FFF).min(2)], &|_| None);
                let r = assemble(&i.text, "", at, true, &Nothing).unwrap_or_else(|e| panic!("{op:02X} {}: {e}", i.text));
                let mut want = i.bytes.clone();
                if op == 0x10 {
                    want[1] = 0;
                }
                assert_eq!(r.lines[0].bytes, want, "{op:02X} {}", i.text);
            }
        }
    }

    fn bytes(s: &str) -> Vec<u8> {
        assemble(&format!("SECTION \"t\", ROM0[$150]\n{s}"), "t.asm", 0, false, &Nothing).unwrap_or_else(|e| panic!("{s}: {e}")).lines.iter().flat_map(|l| l.bytes.clone()).collect()
    }

    #[test]
    fn as_rgbds_has_it() {
        for (s, b) in [
            ("ld a, [hli]\n ld [hld], a", vec![0x2A, 0x32]), ("ldh [rLCDC], a", vec![0xE0, 0x40]), ("ldh a, [$44]\nldh [c], a\nld a, [$ff00+c]", vec![0xF0, 0x44, 0xE2, 0xF2]), ("ld a, [rLY]", vec![0xFA, 0x44, 0xFF]), ("add b\nadd a, 3\nsub [hl]\nxor a", vec![0x80, 0xC6, 3, 0x96, 0xAF]),
            ("ld hl, sp + 4\nld hl, sp - 2\nadd sp, -2", vec![0xF8, 4, 0xF8, 0xFE, 0xE8, 0xFE]), ("jp hl\nrst $28\nstop\nhalt", vec![0xE9, 0xEF, 0x10, 0, 0x76]), ("bit 7, [hl]\nset 0, a\nswap c", vec![0xCB, 0x7E, 0xCB, 0xC7, 0xCB, 0x31]),
            ("Main: jr .x\n.x: jr Main\n jr nz, .x", vec![0x18, 0, 0x18, 0xFC, 0x20, 0xFC]), (": dec a\njr nz, :-\njr :+\n: ret", vec![0x3D, 0x20, 0xFD, 0x18, 0, 0xC9]), ("jr @", vec![0x18, 0xFE]), ("dw `01230123, `3.3.3.3.", vec![0x55, 0x33, 0xAA, 0xAA]),
            ("DEF N EQU 3\nDEF V = 1\nDEF V = V + N\ndb N, V, \"Hi\", -1\ndw $1234\ndl 1", vec![3, 4, b'H', b'i', 0xFF, 0x34, 0x12, 1, 0, 0, 0]), ("ld b, LOW($1234)\nld c, HIGH($1234)\nld d, BANK(@)", vec![6, 0x34, 0xE, 0x12, 0x16, 0]),
            ("rgb $FF0000, $00FF00\nnotes 69, 1\nds 3, 7\ntabb 4, i * i", vec![0x1F, 0, 0xE0, 3, 0xD6, 6, 7, 7, 7, 0, 1, 4, 9]), ("ld a, LCDCF_ON | LCDCF_BGON", vec![0x3E, 0x81]), ("DEF go EQUS \"ld a, \"\ngo 5", vec![0x3E, 5]),
        ] {
            assert_eq!(bytes(s), b, "{s}");
        }
        for bad in ["ld", "frob a", "ld b, $123", "jr $9000", "ld a, nowhere", "ldh [$1234], a", "bit 8, a", "IF 1", "ENDC", "x: nop\nx: nop", "ld [hl], [hl]", "ld hl, de", "push sp", "db 256", "a: nop\n: jr :+"] {
            assert!(assemble(&format!("SECTION \"t\", ROM0\n{bad}"), "", 0, false, &Nothing).is_err(), "{bad}");
        }
        assert!(assemble("nop", "", 0, false, &Nothing).is_err());
    }

    #[test]
    fn macros_and_choices() {
        assert_eq!(bytes("MACRO load\n ld a, \\1\n ld [\\2], a\nENDM\n load 1, $C000\n load $10, $C001"), [0x3E, 1, 0xEA, 0, 0xC0, 0x3E, 0x10, 0xEA, 1, 0xC0]);
        assert_eq!(bytes("MACRO wait\n.w\\@: dec a\n jr nz, .w\\@\n db _NARG\nENDM\n wait\n wait 1, 2"), [0x3D, 0x20, 0xFD, 0, 0x3D, 0x20, 0xFD, 2]);
        assert_eq!(bytes("DEF A2 = 1\nIF A2 == 2\n db 9\nELIF DEF(B2)\n db 1\nELIF A2\n db 2\nELSE\n db 3\nENDC\nREPT 3\n db 9\nENDR\nFOR n, 1, 4\n db n\nENDR"), [2, 9, 9, 9, 1, 2, 3]);
        assert_eq!(bytes("RSSET 4\nDEF one RB 2\nDEF two RW 1\nDEF three RB\n db one, two, three"), [4, 6, 8]);
    }

    #[test]
    fn a_program() {
        let s = "
        TITLE \"TEST\"
        COLOUR ONLY
        SECTION \"VBlank\", ROM0[$40]
        jp Frame
        SECTION \"Main\", ROM0
Start:  ld a, BANK(Table)
        ld [$2000], a
        ld hl, Table
        ld a, [hPad]
        call Far
.loop   jr .loop
Frame:  reti
Copy:
        LOAD \"Moved\", HRAM
Moved:  ld a, HIGH(Table)
        jr Moved
.end:
        ENDL
        SECTION \"Data\", ROMX
Table:  dw Start, 3
        tile \"0123012300000003\"
        tile \"................\"
        tile \"................\"
        tile \"................\"
        tile \"................\"
        tile \"................\"
        tile \"................\"
        tile \"................\"
        SECTION \"Code\", ROMX, BANK[5]
Far:    ret
        SECTION \"Vars\", WRAM0
wOne:   db
wTwo:   ds 4
wEnd:
        SECTION \"High\", HRAM
hPad:   db";
        let p = assemble(s, "t.asm", 0, false, &Nothing).unwrap();
        let at = |b, a| Some(place::new(b, a));
        assert_eq!((p.label("Table"), p.label("Far"), p.label("wEnd"), p.label("Start.loop"), p.label("Moved.end"), p.label("hPad")), (at(1, 0x4000), at(5, 0x4000), at(0, 0xC005), at(0, 0x15E), at(0, 0xFF84), at(0, 0xFF84)));
        let r = p.rom().unwrap();
        assert_eq!((r.len(), &r[0x100..0x104], &r[0x40..0x43]), (0x2_0000, &[0, 0xC3, 0x50, 1][..], &[0xC3, 0x60, 1][..]));
        assert_eq!(r[0x150..0x165], [0x3E, 1, 0xEA, 0, 0x20, 0x21, 0, 0x40, 0xFA, 0x84, 0xFF, 0xCD, 0, 0x40, 0x18, 0xFE, 0xD9, 0x3E, 0x40, 0x18, 0xFC]);
        assert_eq!((&r[0x4000..0x4006], &r[0x4014..0x4016], r[0x1_4000]), (&[0x50, 1, 3, 0, 0x55, 0x33][..], &[1, 1][..], 0xC9));
        let c = crate::cart::Cart::new(&r).unwrap();
        assert!(c.sound && c.whole && c.title == "TEST" && c.colour == crate::cart::Colour::Only);
    }
}
