//! A picture of a program after so many seconds: shot ROM MODEL SECONDS OUT.png [BUTTONS]

use boy_core::cart::Cart;
use boy_core::console::{self, Console, MODELS, Setup};
use std::sync::Arc;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let model = MODELS.iter().find(|m| m.0 == a[1]).expect("auto, dmg, pocket, super or color").1;
    let cart = Cart::open(std::path::Path::new(&a[0])).unwrap_or_else(|e| panic!("{e}"));
    let mut c = Console::new(Arc::new(cart), Setup { model, border: std::env::var("BORDER").is_ok(), opening: std::env::var("OPENING").is_ok(), ..Setup::default() });
    if let Some(b) = a.get(4) {
        c.board.press(console::buttons(&b.split(',').collect::<Vec<_>>()).unwrap());
    }
    let end = (a[2].parse::<f64>().unwrap() * 8_388_608.0) as u64;
    let started = std::time::Instant::now();
    while c.board.now < end {
        c.run(end);
        c.settle();
        c.board.apu.output.clear();
    }
    eprintln!("{:.0} times real, PC {:05X}, messages {:?}", c.seconds() / started.elapsed().as_secs_f64(), c.pc(), c.board.messages);
    let f = &c.board.frame;
    std::fs::write(&a[3], boy_core::png::encode(&f.pixels, f.width, 1, 1)).unwrap();
}
