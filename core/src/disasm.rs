//! The SM83's instructions, as text: the way RGBDS has them.

use crate::cpu::Cpu;
use crate::isa::{self, table, PREFIX};
use crate::place;

pub struct Instruction {
    pub bytes: Vec<u8>,
    pub text: String,
    /// Where it goes to, if it's a jump, branch or call that says.
    pub target: Option<u32>,
    pub is_call: bool,
}
impl Instruction {
    pub fn length(&self) -> u32 {
        self.bytes.len() as u32
    }
}

/// Further on from a place: the same bank of it, or of whatever's after.
pub fn along(at: u32, by: u16) -> u32 {
    let a = place::logical(at).wrapping_add(by);
    if place::is(at) { at & !0xFFFF | a as u32 } else { a as u32 }
}

/// `see` says which bank something's in, for code at `at`; `label` names places, and says where they are from there.
pub fn disassemble(at: u32, see: &dyn Fn(u16) -> u32, read: &dyn Fn(u32) -> u8, label: &dyn Fn(u32) -> Option<String>) -> Instruction {
    let op = read(at);
    let bytes: Vec<u8> = (0..isa::length(op) as u16).map(|i| read(along(at, i))).collect();
    // (Code that's in a bank mostly means that bank, by addresses in the same 16K.)
    let from = place::logical(at);
    let near = |a: u16| if place::is(at) && (0x4000..0x8000).contains(&a) && (0x4000..0x8000).contains(&from) { place::new(place::bank(at), a) } else { see(a) };
    let i = if op == PREFIX { &table()[256 + bytes[1] as usize] } else { &table()[op as usize] };
    if i.name.is_empty() {
        return Instruction { bytes, text: format!("db   ${op:02X}"), target: None, is_call: false };
    }
    let mut target = None;
    let there = |a: u16| label(near(a)).unwrap_or(format!("${a:04X}"));
    let word = || u16::from_le_bytes([bytes[1], bytes[2]]);
    let jumps = matches!(i.name, "jp" | "call");
    let args: Vec<String> = i.args.iter().map(|a| match *a {
        "n8" => format!("${:02X}", bytes[1]),
        // (Often somewhere. But a small number's more likely to be that.)
        "n16" => { let v = word(); if v < 0x150 { format!("${v:04X}") } else { there(v) } }
        "a16" => {
            if jumps {
                target = Some(near(word()));
            }
            there(word())
        }
        "e8" => {
            let to = from.wrapping_add(2).wrapping_add(bytes[1] as i8 as u16);
            target = Some(near(to));
            there(to)
        }
        "[a16]" => format!("[{}]", there(word())),
        "[a8]" => format!("[{}]", there(0xFF00 | bytes[1] as u16)),
        "r8" => signed(bytes[1], false),
        "sp+r8" => format!("sp{}", signed(bytes[1], true)),
        r => {
            if i.name == "rst" {
                target = Some(near(op as u16 & 0x38));
            }
            r.into()
        }
    }).collect();
    let text = if args.is_empty() { i.name.to_string() } else { format!("{:<4} {}", i.name, args.join(", ")) };
    Instruction { bytes, text, target, is_call: isa::is_call(op) }
}
fn signed(v: u8, plus: bool) -> String {
    let v = v as i8 as i32;
    if v < 0 { format!("-${:02X}", -v) } else { format!("{}${v:02X}", if plus { "+" } else { "" }) }
}

/// Where the instruction that's about to run gets or puts something in memory; or none, for ones that don't.
pub fn address(c: &Cpu, read: &dyn Fn(u16) -> u8) -> Option<u16> {
    let op = read(c.pc);
    let one = read(c.pc.wrapping_add(1));
    let i = if op == PREFIX { &table()[256 + one as usize] } else { &table()[op as usize] };
    i.args.iter().find_map(|a| match *a {
        "[bc]" => Some(c.bc()),
        "[de]" => Some(c.de()),
        "[hl]" | "[hl+]" | "[hl-]" => Some(c.hl()),
        "[a16]" => Some(u16::from_le_bytes([one, read(c.pc.wrapping_add(2))])),
        "[a8]" => Some(0xFF00 | one as u16),
        "[c]" => Some(0xFF00 | c.c as u16),
        _ => None,
    })
}
