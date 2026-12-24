//! upkg-handover — der alte Herausgeberschlüssel übergibt an den neuen (`ultar_pkg::handover`).
//! Aufruf: upkg-handover <herausgeber> <alter privkey, datei> <neuer pubkey, datei>
//! Ausgabe: der Inhalt der Datei <herausgeber>.handover, die neben die Schlüssel des Herausgebers
//! ins Image gehört (/etc/ultar/trusted-keys/); mehrere Übergaben stehen darin untereinander.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 4 {
        eprintln!("Aufruf: upkg-handover <herausgeber> <alter privkey-datei> <neuer pubkey-datei>");
        std::process::exit(2);
    }
    let read = |path: &str| std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));
    let made = read(&a[2]).and_then(|old| {
        let new = read(&a[3])?;
        ultar_pkg::handover::sign(&a[1], old.trim(), new.trim())
    });
    match made {
        Ok(text) => print!("{text}"),
        Err(e) => {
            eprintln!("FEHLER: {e}");
            std::process::exit(1);
        }
    }
}
