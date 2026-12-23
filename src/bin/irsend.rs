//! irsend : émet un signal infrarouge.
//!   irsend nec <adresse> <commande>        (décimal ou 0x..)
//!   irsend raw <porteuse_hz> <µs,µs,...>
use lapp_sdk::ir;

fn num(s: &str) -> Option<u32> {
    match s.strip_prefix("0x") {
        Some(h) => u32::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["nec", ad, cmd] => match (num(ad), num(cmd)) {
            (Some(a @ 0..=0xFFFF), Some(c @ 0..=0xFF)) => Some(ir::send_nec(a as u16, c as u8)),
            _ => None,
        },
        ["raw", hz, list] => match (num(hz), list.split(',').map(num).collect::<Option<Vec<u32>>>()) {
            (Some(h), Some(p)) => Some(ir::transmit(h, &p)),
            _ => None,
        },
        _ => None,
    };
    match r {
        Some(Ok(())) => println!("envoyé"),
        Some(Err(e)) => {
            eprintln!("irsend : {e}");
            std::process::exit(1);
        }
        None => {
            eprintln!("usage : irsend nec <adresse> <commande> | irsend raw <hz> <us,us,...>");
            std::process::exit(2);
        }
    }
}
