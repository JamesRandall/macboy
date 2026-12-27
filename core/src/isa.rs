//! The SM83's instructions, as RGBDS writes them. `n8` and `n16` are a number,
//! `a8` and `a16` somewhere in memory, `e8` a branch, and `r8` what's added to SP.

use std::sync::OnceLock;

pub struct Op {
    pub name: &'static str,
    pub args: &'static [&'static str],
}

const R: [&str; 8] = ["b", "c", "d", "e", "h", "l", "[hl]", "a"];
const FIRST: &str = "\
nop|ld bc,n16|ld [bc],a|inc bc|inc b|dec b|ld b,n8|rlca|ld [a16],sp|add hl,bc|ld a,[bc]|dec bc|inc c|dec c|ld c,n8|rrca|\
stop|ld de,n16|ld [de],a|inc de|inc d|dec d|ld d,n8|rla|jr e8|add hl,de|ld a,[de]|dec de|inc e|dec e|ld e,n8|rra|\
jr nz,e8|ld hl,n16|ld [hl+],a|inc hl|inc h|dec h|ld h,n8|daa|jr z,e8|add hl,hl|ld a,[hl+]|dec hl|inc l|dec l|ld l,n8|cpl|\
jr nc,e8|ld sp,n16|ld [hl-],a|inc sp|inc [hl]|dec [hl]|ld [hl],n8|scf|jr c,e8|add hl,sp|ld a,[hl-]|dec sp|inc a|dec a|ld a,n8|ccf";
const LAST: &str = "\
ret nz|pop bc|jp nz,a16|jp a16|call nz,a16|push bc|add a,n8|rst $00|ret z|ret|jp z,a16|-|call z,a16|call a16|adc a,n8|rst $08|\
ret nc|pop de|jp nc,a16|-|call nc,a16|push de|sub a,n8|rst $10|ret c|reti|jp c,a16|-|call c,a16|-|sbc a,n8|rst $18|\
ldh [a8],a|pop hl|ldh [c],a|-|-|push hl|and a,n8|rst $20|add sp,r8|jp hl|ld [a16],a|-|-|-|xor a,n8|rst $28|\
ldh a,[a8]|pop af|ldh a,[c]|di|-|push af|or a,n8|rst $30|ld hl,sp+r8|ld sp,hl|ld a,[a16]|ei|-|-|cp a,n8|rst $38";

/// The first 256, then those after $CB. One there isn't has no name.
pub fn table() -> &'static [Op] {
    static T: OnceLock<Vec<Op>> = OnceLock::new();
    T.get_or_init(|| {
        let mut all: Vec<String> = FIRST.split('|').map(String::from).collect();
        (0..64).for_each(|i| all.push(if i == 0x36 { "halt".into() } else { format!("ld {},{}", R[i >> 3], R[i & 7]) }));
        (0..64).for_each(|i| all.push(format!("{} a,{}", ["add", "adc", "sub", "sbc", "and", "xor", "or", "cp"][i >> 3], R[i & 7])));
        all.extend(LAST.split('|').map(String::from));
        (0..64).for_each(|i| all.push(format!("{} {}", ["rlc", "rrc", "rl", "rr", "sla", "sra", "swap", "srl"][i >> 3], R[i & 7])));
        (0..192).for_each(|i| all.push(format!("{} {},{}", ["bit", "res", "set"][i >> 6], i >> 3 & 7, R[i & 7])));
        all.into_iter().map(|s| {
            let s: &'static str = if s == "-" { "" } else { s.leak() };
            let (name, args) = s.split_once(' ').unwrap_or((s, ""));
            Op { name, args: args.split(',').filter(|a| !a.is_empty()).collect::<Vec<_>>().leak() }
        }).collect()
    })
}

pub const PREFIX: u8 = 0xCB;
/// Bytes in the whole instruction. (STOP's second is only there by custom, but the processor does skip it.)
pub fn length(op: u8) -> u32 {
    let has = |w: &str| table()[op as usize].args.iter().any(|a| a.contains(w));
    if op == PREFIX || op == 0x10 { 2 } else if has("16") { 3 } else { 1 + (has("n8") || has("a8") || has("e8") || has("r8")) as u32 }
}
/// CALL and RST, whether they're always taken or not.
pub fn is_call(op: u8) -> bool {
    matches!(op, 0xC4 | 0xCC | 0xCD | 0xD4 | 0xDC) || op & 0xC7 == 0xC7
}
