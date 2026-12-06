//! Klicks zwischen zwei Abfragen, wie `eingabe::pumpen` sie meldet.

use super::*;

const LINKS: u16 = 0x110;

/// Eine Abfrage wie im Kern: die Pakete seit der letzten (der Treiber nimmt jedes in die Folge
/// auf, der letzte Stand bleibt), dann die wartenden Wechsel, dann der letzte Stand.
fn abfrage(folge: &mut Folge, alt: &mut Stand, pakete: &[Stand]) -> Vec<Ereignis> {
    pakete.iter().for_each(|p| folge.paket(*p));
    let mut aus = Vec::new();
    while let Some(stand) = folge.naechster() {
        melden(alt, stand, |e| aus.push(e));
    }
    if let Some(letzter) = pakete.last() {
        melden(alt, *letzter, |e| aus.push(e));
    }
    aus
}

fn klicks(aus: &[Ereignis]) -> Vec<bool> {
    aus.iter()
        .filter_map(|e| match e {
            Ereignis::Taste(LINKS, unten) => Some(*unten),
            _ => None,
        })
        .collect()
}

fn stand(x: i32, y: i32, tasten: u8) -> Stand {
    Stand { x, y, tasten }
}

#[test]
fn druecken_und_loslassen_in_einer_abfrage_bleiben_ein_klick_an_seiner_stelle() {
    let mut folge = Folge::new();
    let mut alt = stand(640, 400, 0);
    // das Tor: Zeiger auf die Kachel, zweimal gemeldet, Drücken, 120 ms später Loslassen –
    // alles vor der nächsten Abfrage
    let aus = abfrage(
        &mut folge,
        &mut alt,
        &[
            stand(488, 772, 0),
            stand(488, 772, 0),
            stand(488, 772, 1),
            stand(488, 772, 0),
        ],
    );
    assert_eq!(
        aus,
        vec![
            Ereignis::Achse(0, 488),
            Ereignis::Achse(1, 772),
            Ereignis::Taste(LINKS, true),
            Ereignis::Taste(LINKS, false),
        ]
    );
    assert_eq!(alt, stand(488, 772, 0));
}

#[test]
fn nur_der_letzte_stand_verloere_den_klick() {
    // so meldete der Kern bisher: der Stand nach dem Loslassen gleicht dem vor dem Drücken
    let mut alt = stand(640, 400, 0);
    let mut aus = Vec::new();
    melden(&mut alt, stand(488, 772, 0), |e| aus.push(e));
    assert!(klicks(&aus).is_empty());
}

#[test]
fn ein_klick_ueber_zwei_abfragen_wird_genau_einmal_gemeldet() {
    let mut folge = Folge::new();
    let mut alt = stand(0, 0, 0);
    let erste = abfrage(&mut folge, &mut alt, &[stand(10, 10, 1)]);
    let zweite = abfrage(&mut folge, &mut alt, &[stand(10, 10, 1), stand(12, 10, 0)]);
    assert_eq!(klicks(&erste), vec![true]);
    assert_eq!(klicks(&zweite), vec![false]);
    assert!(abfrage(&mut folge, &mut alt, &[]).is_empty());
}

#[test]
fn ein_doppelklick_bleibt_zwei_klicks() {
    let mut folge = Folge::new();
    let mut alt = stand(5, 5, 0);
    let p = [
        stand(5, 5, 1),
        stand(5, 5, 0),
        stand(5, 5, 1),
        stand(5, 5, 0),
    ];
    assert_eq!(
        klicks(&abfrage(&mut folge, &mut alt, &p)),
        vec![true, false, true, false]
    );
}

#[test]
fn die_rechte_taste_und_die_mitte_haben_ihre_codes() {
    let mut folge = Folge::new();
    let mut alt = stand(0, 0, 0);
    let aus = abfrage(
        &mut folge,
        &mut alt,
        &[stand(0, 0, 2), stand(0, 0, 6), stand(0, 0, 0)],
    );
    assert_eq!(
        aus,
        vec![
            Ereignis::Taste(0x111, true),
            Ereignis::Taste(0x112, true),
            Ereignis::Taste(0x111, false),
            Ereignis::Taste(0x112, false),
        ]
    );
}

#[test]
fn eine_volle_folge_endet_auf_dem_richtigen_stand() {
    let mut folge = Folge::new();
    let mut alt = stand(0, 0, 0);
    let pakete: Vec<Stand> = (0..(PLAETZE as i32 * 3))
        .map(|i| stand(i, 0, (i % 2 == 0) as u8))
        .collect();
    let aus = abfrage(&mut folge, &mut alt, &pakete);
    let k = klicks(&aus);
    assert!(k.len() <= PLAETZE + 1, "begrenzt: {}", k.len());
    // abwechselnd gedrückt und losgelassen, nie zweimal dasselbe
    assert!(k.windows(2).all(|w| w[0] != w[1]));
    assert_eq!(alt, *pakete.last().unwrap());
    assert_eq!(alt.tasten, 0);
}

#[test]
fn bewegung_ohne_tasten_fuellt_die_folge_nicht() {
    let mut folge = Folge::new();
    for i in 0..1000 {
        folge.paket(stand(i, i, 0));
    }
    assert!(folge.naechster().is_none());
}

#[test]
fn leeren_verwirft_alte_klicks() {
    let mut folge = Folge::new();
    folge.paket(stand(1, 1, 1));
    folge.paket(stand(1, 1, 0));
    folge.leeren();
    assert!(folge.naechster().is_none());
    // das nächste Drücken ist wieder ein Wechsel
    folge.paket(stand(2, 2, 1));
    assert_eq!(folge.naechster(), Some(stand(2, 2, 1)));
}
