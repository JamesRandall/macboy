//! Cartridges, as they come: what files are wrapped in, and what a ROM's header says.

use std::io::Read;
use std::path::Path;

/// The chip that switches a cartridge's banks, by the header.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Chip {
    None,
    Mbc1,
    /// An MBC1 wired for several games, with four bits of bank and not five.
    Multicart,
    Mbc2,
    Mbc3,
    Mbc5,
    Mbc7,
    Camera,
    HuC1,
    HuC3,
}
impl Chip {
    pub fn name(self) -> &'static str {
        match self {
            Chip::None => "None",
            Chip::Mbc1 => "MBC1",
            Chip::Multicart => "MBC1 (several games)",
            Chip::Mbc2 => "MBC2",
            Chip::Mbc3 => "MBC3",
            Chip::Mbc5 => "MBC5",
            Chip::Mbc7 => "MBC7 (with a tilt sensor)",
            Chip::Camera => "Camera",
            Chip::HuC1 => "HuC1",
            Chip::HuC3 => "HuC3",
        }
    }
}

/// What the header says about colour.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Colour {
    No,
    /// It uses it, and does without.
    Yes,
    /// It wants a Game Boy Color.
    Only,
}

#[derive(Clone)]
pub struct Cart {
    pub rom: Vec<u8>,
    pub chip: Chip,
    pub ram: usize,
    pub battery: bool,
    pub clock: bool,
    pub rumble: bool,
    pub colour: Colour,
    /// It has something for a Super Game Boy.
    pub sgb: bool,
    pub title: String,
    pub code: String,
    pub maker: String,
    pub japan: bool,
    pub version: u8,
    pub checksum: u8,
    /// Whether the header adds up to what it says; and whether the whole ROM does.
    pub sound: bool,
    pub whole: bool,
    /// A number that's different for every ROM.
    pub id: u32,
}

const BIGGEST: usize = 8 << 20;

impl Cart {
    pub fn open(path: &Path) -> Result<Cart, String> {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let b = std::fs::read(path).map_err(|e| format!("“{name}” can’t be read: {e}."))?;
        Cart::new(&b)
    }

    /// From a file's bytes: a ROM, or a ZIP or gzip with one in.
    pub fn new(b: &[u8]) -> Result<Cart, String> {
        let mut rom = unwrap(b)?.into_owned();
        // (Copiers used to put 512 bytes of their own before it.)
        if rom.len() % 0x4000 == 512 && header(&rom[512..]) && !header(&rom) {
            rom.drain(..512);
        }
        if rom.len() < 0x150 {
            return Err("It’s too small to be a Game Boy ROM.".into());
        }
        if crate::boot::which(&rom).is_some() {
            return Err("That’s a console’s boot ROM, not a game. It can be added in Settings.".into());
        }
        if rom.len() > BIGGEST {
            return Err("It’s too big to be a Game Boy ROM.".into());
        }
        // (Banks are found by the bits of their numbers.)
        let n = rom.len().next_power_of_two().max(0x8000);
        rom.resize(n, 0xFF);
        let text = |at: usize, n: usize| -> String { rom[at..at + n].iter().take_while(|c| **c != 0).filter(|c| (32..127).contains(*c)).map(|c| *c as char).collect::<String>().trim().into() };
        let kind = rom[0x147];
        let chip = match kind {
            0x01..=0x03 if several(&rom) => Chip::Multicart,
            0x01..=0x03 => Chip::Mbc1,
            0x05 | 0x06 => Chip::Mbc2,
            0x0F..=0x13 => Chip::Mbc3,
            0x19..=0x1E => Chip::Mbc5,
            0x22 => Chip::Mbc7,
            0xFC => Chip::Camera,
            0xFE => Chip::HuC3,
            0xFF => Chip::HuC1,
            0x0B..=0x0D => return Err("Its cartridge has an MMM01, which MacBoy doesn’t do yet.".into()),
            0x20 => return Err("Its cartridge has an MBC6, which MacBoy doesn’t do yet.".into()),
            0xFD => return Err("Its cartridge has a TAMA5, which MacBoy doesn’t do yet.".into()),
            _ => Chip::None,
        };
        let sized = match rom[0x149] { 1 => 0x800, 2 => 0x2000, 3 => 0x8000, 4 => 0x2_0000, 5 => 0x1_0000, _ => 0 };
        let ram = match (chip, kind) {
            (Chip::Mbc2, _) => 512,
            (Chip::Mbc7, _) => 256,
            (Chip::Camera, _) => 0x2_0000,
            (Chip::HuC1 | Chip::HuC3, _) => sized.max(0x2000),
            (_, 0x02 | 0x03 | 0x08 | 0x09 | 0x10 | 0x12 | 0x13 | 0x1A | 0x1B | 0x1D | 0x1E) => sized,
            _ => 0,
        };
        let colour = match rom[0x143] { 0xC0 => Colour::Only, c if c & 0x80 != 0 => Colour::Yes, _ => Colour::No };
        // (Later games have a code where the end of the title was.)
        let (title, code) = if colour != Colour::No && (0x13F..0x143).all(|i| rom[i].is_ascii_uppercase() || rom[i].is_ascii_digit()) { (text(0x134, 11), text(0x13F, 4)) } else { (text(0x134, if colour == Colour::No { 16 } else { 15 }), String::new()) };
        let sum = rom[0x134..0x14D].iter().fold(0u8, |s, b| s.wrapping_sub(*b).wrapping_sub(1));
        let all = rom.iter().enumerate().filter(|b| !matches!(b.0, 0x14E | 0x14F)).fold(0u16, |s, b| s.wrapping_add(*b.1 as u16));
        Ok(Cart {
            chip, ram, colour, title, code,
            battery: matches!(kind, 0x03 | 0x06 | 0x09 | 0x0F | 0x10 | 0x13 | 0x1B | 0x1E | 0x22 | 0xFC | 0xFE | 0xFF),
            clock: matches!(kind, 0x0F | 0x10 | 0xFE),
            rumble: matches!(kind, 0x1C..=0x1E),
            sgb: rom[0x146] == 3 && rom[0x14B] == 0x33,
            maker: if rom[0x14B] == 0x33 { text(0x144, 2) } else { format!("{:02X}", rom[0x14B]) },
            japan: rom[0x14A] == 0, version: rom[0x14C], checksum: rom[0x14D], sound: sum == rom[0x14D], whole: all == u16::from_be_bytes([rom[0x14E], rom[0x14F]]),
            id: hash(&rom), rom,
        })
    }

    pub fn region_name(&self) -> &'static str {
        match self.code.chars().nth(3) {
            Some('J') => "Japan",
            Some('E') => "North America",
            Some('P' | 'X' | 'Y' | 'Z') => "Europe",
            Some('D') => "Germany",
            Some('F') => "France",
            Some('S') => "Spain",
            Some('I') => "Italy",
            _ if self.japan => "Japan",
            _ => "",
        }
    }
    /// What it keeps, if it has a battery to keep it with.
    pub fn save_name(&self) -> &'static str {
        match (self.battery, self.chip, self.ram > 0) {
            (false, ..) => "",
            (_, Chip::Mbc7, _) => "EEPROM",
            (_, _, true) if self.clock => "RAM and a clock",
            (_, _, true) => "RAM",
            _ if self.clock => "A clock",
            _ => "",
        }
    }
}

fn hash(b: &[u8]) -> u32 {
    b.iter().fold(0x811C_9DC5, |h, b| (h ^ *b as u32).wrapping_mul(0x0100_0193))
}
/// Whether there's a header that adds up.
fn header(rom: &[u8]) -> bool {
    rom.len() >= 0x150 && rom[0x134..0x14D].iter().fold(0u8, |s, b| s.wrapping_sub(*b).wrapping_sub(1)) == rom[0x14D] && rom[0x134..0x14D].iter().any(|b| *b != 0)
}
/// Whether an MBC1's cartridge holds several games: each quarter of its megabyte that has one starts with the same 48 bytes as the first.
fn several(rom: &[u8]) -> bool {
    rom.len() == 0x10_0000 && (1..4).filter(|i| rom[i * 0x4_0000 + 0x104..][..0x30] == rom[0x104..0x134]).count() >= 1 && rom[0x104..0x134].iter().any(|b| *b != rom[0x104])
}

/// Whether a file's name is one a ROM might have.
pub fn is_rom_name(n: &str) -> bool {
    let l = n.to_lowercase();
    [".gb", ".gbc", ".sgb", ".cgb"].iter().any(|e| l.ends_with(e))
}

/// Takes a file out of whatever it's compressed in.
pub fn unwrap(b: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>, String> {
    if b.starts_with(&[0x1F, 0x8B]) {
        let mut out = vec![];
        flate2::read::GzDecoder::new(b).take(BIGGEST as u64 + 1024).read_to_end(&mut out).map_err(|_| "It’s compressed, but damaged.")?;
        return Ok(out.into());
    }
    if b.starts_with(b"PK\x03\x04") {
        return unzip(b).map(|b| b.into());
    }
    if b.starts_with(b"7z\xBC\xAF") {
        return Err("It’s a 7-Zip archive: take the ROM out of it first.".into());
    }
    Ok(b.into())
}

/// The ROM in a ZIP: the first file that's called one, or else the biggest.
fn unzip(b: &[u8]) -> Result<Vec<u8>, String> {
    let bad = || "The ZIP’s damaged.".to_string();
    let le = |at: usize, n: usize| b.get(at..at + n).map(|b| b.iter().rev().fold(0usize, |v, b| v << 8 | *b as usize)).ok_or_else(bad);
    let end = (0..=b.len().saturating_sub(22)).rev().take(70_000).find(|i| b[*i..].starts_with(b"PK\x05\x06")).ok_or_else(bad)?;
    let (n, mut at) = (le(end + 10, 2)?, le(end + 16, 4)?);
    let mut best: Option<(bool, usize, usize, usize, usize)> = None;
    for _ in 0..n {
        if b.get(at..at + 4) != Some(b"PK\x01\x02") {
            return Err(bad());
        }
        let (method, packed, size, name, local) = (le(at + 10, 2)?, le(at + 20, 4)?, le(at + 24, 4)?, le(at + 28, 2)?, le(at + 42, 4)?);
        let text = String::from_utf8_lossy(b.get(at + 46..at + 46 + name).ok_or_else(bad)?).to_string();
        at += 46 + name + le(at + 30, 2)? + le(at + 32, 2)?;
        let is = is_rom_name(&text);
        if !text.ends_with('/') && best.as_ref().is_none_or(|x| (is, size) > (x.0, x.2)) {
            best = Some((is, packed, size, method, local));
        }
    }
    let (_, packed, size, method, local) = best.ok_or("There’s nothing in the ZIP.")?;
    let from = local + 30 + le(local + 26, 2)? + le(local + 28, 2)?;
    let d = b.get(from..from + packed).ok_or_else(bad)?;
    match method {
        0 => Ok(d.to_vec()),
        8 => {
            let mut v = vec![];
            flate2::read::DeflateDecoder::new(d).take(size.min(BIGGEST + 1024) as u64).read_to_end(&mut v).map_err(|_| bad())?;
            Ok(v)
        }
        _ => Err("The ZIP’s compressed in a way that isn’t supported.".into()),
    }
}
