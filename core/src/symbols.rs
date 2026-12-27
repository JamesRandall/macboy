//! Names for addresses: programs' own, symbol files', the hardware's, and where source lines are.

use crate::{names, place};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

#[derive(Default)]
pub struct Symbols {
    /// By where they really are: see `place::fold`. The last named wins.
    by_address: BTreeMap<u32, (String, u32)>,
    by_name: HashMap<String, u32>,
    pub files: Vec<String>,
    /// Address, file, line, and the address as it was given; in order. Line 0 ends some code.
    lines: Vec<(u32, u32, u32, u32)>,
}

impl Symbols {
    pub fn len(&self) -> usize {
        self.by_name.len()
    }
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
    pub fn clear(&mut self) {
        *self = Symbols::default();
    }
    pub fn add(&mut self, name: &str, address: u32) {
        self.by_name.insert(name.to_lowercase(), address);
        self.by_address.insert(place::fold(address), (name.into(), address));
    }
    pub fn address(&self, name: &str) -> Option<u32> {
        // (A C compiler's names have an underscore before them.)
        let l = name.to_lowercase();
        self.by_name.get(&l).or_else(|| self.by_name.get(&format!("_{l}"))).copied().or_else(|| names::address(name).map(|a| place::new(0, a)))
    }
    pub fn exact(&self, a: u32) -> Option<&str> {
        self.by_address.get(&place::fold(a)).map(|s| s.0.as_str())
    }
    /// A name of its own, or the hardware's.
    pub fn label(&self, a: u32) -> Option<String> {
        self.exact(a).map(String::from).or_else(|| names::hardware(a))
    }
    /// The symbol an address is in, where that is, and how far in.
    pub fn at(&self, a: u32) -> Option<(&str, u32, u32)> {
        let a = place::fold(a);
        // (Only from the same bank, and memory's names are for small things.)
        let (bank, most) = if a < 0x100_0000 { (0x3FFF, 0x1000) } else { (0xFFF, 0x100) };
        let (from, n) = self.by_address.range(a & !bank..=a).next_back()?;
        (a - from < most).then_some((n.0.as_str(), n.1, a - from))
    }
    /// "main", "main+$14".
    pub fn describe(&self, a: u32) -> Option<String> {
        names::hardware(a).or_else(|| self.at(a).map(|(s, _, off)| if off == 0 { s.into() } else { format!("{s}+${off:X}") }))
    }
    pub fn name(&self, a: u32) -> String {
        self.describe(a).unwrap_or_else(|| place::text(a))
    }

    pub fn search(&self, text: &str, max: usize) -> Vec<(String, u32)> {
        let t = text.to_lowercase();
        let mut v: Vec<(String, u32)> = self.by_address.values().cloned().chain(names::all()).filter(|s| s.0.to_lowercase().contains(&t)).collect();
        v.sort_by_key(|s| (s.0.to_lowercase() != t, !s.0.to_lowercase().starts_with(&t), s.1));
        v.truncate(max);
        v
    }

    pub fn line(&self, a: u32) -> Option<(&str, u32)> {
        let a = place::fold(a);
        let i = self.lines.partition_point(|l| l.0 <= a);
        let l = self.lines[..i].last()?;
        (l.2 != 0).then(|| (self.files[l.1 as usize].as_str(), l.2))
    }
    /// The first address of a line, or the next with any code.
    pub fn line_address(&self, file: &str, line: u32) -> Option<(u32, u32)> {
        let tail = |p: &str| p.rsplit(['/', '\\']).next().unwrap_or(p).to_lowercase();
        let exact: Vec<u32> = (0..self.files.len() as u32).filter(|&i| self.files[i as usize] == file).collect();
        let files = if exact.is_empty() { (0..self.files.len() as u32).filter(|&i| tail(&self.files[i as usize]) == tail(file)).collect() } else { exact };
        self.lines.iter().filter(|l| files.contains(&l.1) && l.2 >= line && l.2 < line + 20).min_by_key(|l| (l.2, l.0)).map(|l| (l.3, l.2))
    }

    /// Lines of source: where each is, how long, its file, and its number.
    fn take_lines(&mut self, mut v: Vec<(u32, u32, u32, u32)>) {
        v.sort_by_key(|l| (place::fold(l.0), l.1, l.2, l.3));
        let mut end = None;
        for (whole, length, file, line) in v {
            let at = place::fold(whole);
            if let Some(e) = end.filter(|e| *e < at) {
                self.lines.push((e, 0, 0, 0));
            }
            self.lines.push((at, file, line, whole));
            end = Some(at + length);
        }
        if let Some(e) = end {
            self.lines.push((e, 0, 0, 0));
        }
        self.lines.sort_by_key(|l| (l.0, l.2 != 0));
    }

    /// Takes in what's known of a program that's been assembled here.
    pub fn take(&mut self, p: &crate::asm::Program) {
        // (A constant has a value but isn't the name of a place. If they're called the same but for capitals, it's the place that's wanted.)
        p.labels.iter().filter(|l| !l.2).for_each(|(n, a, _)| { self.by_name.insert(n.to_lowercase(), *a); });
        p.labels.iter().filter(|l| l.2).for_each(|(n, a, _)| self.add(n, *a));
        let base = self.files.len() as u32;
        self.files.extend(p.files.iter().cloned());
        self.take_lines(p.lines.iter().filter(|l| l.line > 0).map(|l| (l.address, l.bytes.len() as u32, base + l.file as u32, l.line)).collect());
    }

    /// Reads a symbol file: RGBDS's, or anything with a name and an address to a line, however it's put.
    /// Says how many names and lines there were.
    pub fn load(&mut self, path: &Path) -> Result<(usize, usize), String> {
        let b = std::fs::read(path).map_err(|e| e.to_string())?;
        let t = String::from_utf8_lossy(&b);
        let before = (self.len(), self.lines.len());
        self.plain(&t);
        if (self.len(), self.lines.len()) == before && before.0 == 0 {
            return Err("There are no symbols in it.".into());
        }
        Ok((self.len() - before.0, self.lines.len() - before.1))
    }

    fn plain(&mut self, t: &str) {
        let mut section = String::new();
        for l in t.lines() {
            let l = l.split(';').next().unwrap().trim();
            if l.starts_with('[') && l.ends_with(']') {
                section = l.trim_matches(['[', ']']).to_lowercase();
                continue;
            }
            if !matches!(section.as_str(), "" | "labels" | "symbols" | "definitions") {
                continue;
            }
            if let Some((n, a)) = parse(l) {
                if section == "definitions" { self.by_name.insert(n.to_lowercase(), a); } else { self.add(&n, a) }
            }
        }
    }
}

/// A line with a name and an address, whichever way round.
fn parse(l: &str) -> Option<(String, u32)> {
    let w: Vec<&str> = l.split([' ', '\t', '=', ',']).filter(|w| !w.is_empty()).collect();
    let hex = |h: &str| u32::from_str_radix(h, 16).ok();
    let named = |w: &str| {
        let n = w.trim_end_matches(':');
        (n.starts_with(|c: char| c.is_ascii_alphabetic() || "_@.!".contains(c)) && n.len() > 1 && !n.eq_ignore_ascii_case("equ")).then(|| n.to_string())
    };
    // GBDK's: "DEF _main 0x14000", with the bank above the address.
    if let ["DEF", n, a] = w[..] {
        return Some((named(n)?, place::new((hex(a.strip_prefix("0x")?)? >> 16) as u16, hex(&a[2..])? as u16)));
    }
    // "01:4000", "$C000", "0xC000"
    let marked = |w: &str| place::parse(w).or_else(|| hex(w.strip_prefix('$').or(w.strip_prefix("0x"))?.trim_end_matches(':')));
    let bare = |w: &str| if (4..=8).contains(&w.len()) { hex(w) } else { None };
    let i = w.iter().position(|w| marked(w).is_some()).or_else(|| w.iter().position(|w| bare(w).is_some() && w.starts_with(|c: char| c.is_ascii_digit()))).or_else(|| w.iter().rposition(|w| bare(w).is_some()))?;
    let a = marked(w[i]).or_else(|| bare(w[i]))?;
    let n = w.iter().enumerate().filter(|(k, _)| *k != i).find_map(|(_, w)| named(w))?;
    Some((n, a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_of_symbols() {
        let p = place::new;
        for (l, n, a) in [("00:0150 Start", "Start", p(0, 0x150)), ("1ff:4001 Far.loop", "Far.loop", p(0x1FF, 0x4001)), ("BOOT:0000 Boot", "Boot", p(place::BOOT, 0)), ("01:d000 wBig", "wBig", p(1, 0xD000)), ("main = $C080", "main", 0xC080), ("Reset 0x0100", "Reset", 0x100), ("DEF _main 0x24010", "_main", p(2, 0x4010))] {
            assert_eq!(parse(l), Some((n.into(), a)), "{l}");
        }
        assert_eq!(parse("nothing here"), None);
        assert_eq!(parse("Bank\tAddr\tLabel"), None);
    }

    #[test]
    fn files_of_symbols() {
        let f = std::env::temp_dir().join(format!("macboy-symbols-{}.sym", std::process::id()));
        std::fs::write(&f, "; File generated by rgblink\n00:0150 Start\n00:0153 Start.loop\n02:4000 Far\n00:c005 wScore\n").unwrap();
        let mut s = Symbols::default();
        assert_eq!(s.load(&f).unwrap().0, 4);
        let p = place::new;
        assert_eq!((s.describe(p(0, 0x155)).as_deref(), s.address("wscore"), s.exact(p(0, 0xE005)), s.describe(p(1, 0x4000)), s.describe(p(2, 0x4010)).as_deref()), (Some("Start.loop+$2"), Some(p(0, 0xC005)), Some("wScore"), None, Some("Far+$10")));
        assert_eq!((s.describe(p(0, 0xFF40)).as_deref(), s.address("rLCDC")), (Some("rLCDC"), Some(p(0, 0xFF40))));
        std::fs::remove_file(&f).unwrap();
    }
}
