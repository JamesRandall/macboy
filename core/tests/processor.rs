//! The processor by itself, against SingleStepTests' sm83: a thousand of
//! each instruction, with everything it reads and writes and when. They're
//! not included: MACBOY_SM83_TESTS says where the `v1` folder is.

use boy_core::cpu::{Bus, Cpu};
use serde_json::Value;

#[derive(Default)]
struct Flat {
    ram: Vec<u8>,
    cycles: Vec<Option<(u16, u8, bool)>>,
}
impl Bus for Flat {
    fn read(&mut self, a: u16) -> u8 {
        self.cycles.push(Some((a, self.ram[a as usize], false)));
        self.ram[a as usize]
    }
    fn write(&mut self, a: u16, v: u8) {
        self.cycles.push(Some((a, v, true)));
        self.ram[a as usize] = v;
    }
    fn idle(&mut self) {
        self.cycles.push(None);
    }
}

const NAMES: [&str; 8] = ["a", "b", "c", "d", "e", "f", "h", "l"];

fn set(c: &mut Cpu, v: &Value) {
    let n = |k: &str| v[k].as_u64().unwrap() as u8;
    [c.a, c.b, c.c, c.d, c.e, c.f, c.h, c.l] = NAMES.map(n);
    (c.sp, c.pc) = (v["sp"].as_u64().unwrap() as u16, v["pc"].as_u64().unwrap() as u16);
    c.ime = v["ime"] == 1;
}

#[test]
fn single_steps() {
    let Ok(folder) = std::env::var("MACBOY_SM83_TESTS") else { return };
    let mut b = Flat { ram: vec![0; 0x1_0000], ..Default::default() };
    let (mut total, mut wrong) = (0, vec![]);
    for f in std::fs::read_dir(folder).unwrap() {
        let f = f.unwrap().path();
        if f.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let all: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
        for t in all.as_array().unwrap() {
            let mut c = Cpu::default();
            set(&mut c, &t["initial"]);
            let bytes = |v: &Value| v["ram"].as_array().unwrap().iter().map(|r| (r[0].as_u64().unwrap() as usize, r[1].as_u64().unwrap() as u8)).collect::<Vec<_>>();
            bytes(&t["initial"]).iter().for_each(|r| b.ram[r.0] = r.1);
            b.cycles.clear();
            c.step(&mut b);
            let end = &t["final"];
            let mut ok = NAMES.iter().zip([c.a, c.b, c.c, c.d, c.e, c.f, c.h, c.l]).all(|(n, v)| end[*n] == v) && end["sp"] == c.sp && end["ime"] == c.ime as u8 && bytes(end).iter().all(|r| b.ram[r.0] == r.1);
            let name = t["name"].as_str().unwrap();
            // (How long the two that stop it take, and what comes after STOP, are the author's own emulator's, not a console's.)
            if name.starts_with("10 ") || name.starts_with("76 ") {
                ok &= c.stopped || c.halted || name.starts_with("10 ");
            } else {
                ok &= end["pc"] == c.pc;
                let want = t["cycles"].as_array().unwrap();
                ok &= want.len() == b.cycles.len() && want.iter().zip(&b.cycles).all(|(w, g)| match g {
                    None => w[2] == "---",
                    Some((a, v, write)) => w[0] == *a && w[1] == *v && w[2] == if *write { "-wm" } else { "r-m" },
                });
            }
            total += 1;
            if !ok {
                wrong.push(name.to_string());
            }
        }
    }
    println!("SingleStepTests: {} of {total}", total - wrong.len());
    assert!(wrong.is_empty() && total > 0, "{} wrong, such as {:?}", wrong.len(), &wrong[..wrong.len().min(20)]);
}
