//! Makes one Argon2id hash and checks it again and again (kernel test: the vector registers of a
//! program must survive interrupts, system calls and changes of the core). `hashloop [rounds]`.
use ultar_auth::hash::{check, make, Cost};

fn main() {
    let rounds: u32 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    let secret = b"24680135792";
    let Ok(phc) = make(secret, Cost::STANDARD) else {
        println!("HASHLOOP: FEHLER make");
        return;
    };
    let mut bad = 0;
    for _ in 0..rounds {
        if !check(secret, &phc) {
            bad += 1;
        }
        if check(b"13579", &phc) {
            bad += 1000;
        }
    }
    if bad == 0 {
        println!("HASHLOOP: ALLES OK ({rounds} rounds)");
    } else {
        println!("HASHLOOP: FEHLER {bad} of {rounds} checks wrong");
    }
}
