//! Der IPv4-Kopf eines eingegangenen Pakets: was der Kern ansieht, bevor Brandmauer und Sockets
//! gefragt werden. Rein; die Bytes kommen aus dem Netz.

/// Was aus dem Kopf gebraucht wird.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kopf {
    /// Absender
    pub quelle: [u8; 4],
    /// Empfänger
    pub ziel: [u8; 4],
    /// Protokoll ([`crate::TCP`], [`crate::UDP`], [`crate::ICMP`] …)
    pub proto: u8,
    /// wo der Inhalt beginnt
    pub inhalt: usize,
    /// wo das Paket endet (nie hinter den empfangenen Bytes)
    pub ende: usize,
}

/// Liest den Kopf von `paket`. `None`: verwerfen – kein IPv4, ein Kopf, der nicht in das Paket passt,
/// oder ein **Bruchstück** (Versatz ≠ 0 oder „weitere folgen“). Der Kern setzt nichts zusammen: das
/// erste Stück käme als gekürztes Datagramm an, und bei jedem weiteren stünden an der Stelle der
/// Ports Bytes aus dem Inhalt, die nicht der Absender im Kopf gewählt haben muss.
pub fn ipv4(paket: &[u8]) -> Option<Kopf> {
    let k: &[u8; 20] = paket.first_chunk()?;
    let inhalt = usize::from(k[0] & 0xf) * 4;
    let ende = usize::from(u16::from_be_bytes([k[2], k[3]])).min(paket.len());
    let bruchstueck = u16::from_be_bytes([k[6], k[7]]) & 0x3fff != 0;
    if k[0] >> 4 != 4 || inhalt < 20 || ende < inhalt || bruchstueck {
        return None;
    }
    Some(Kopf {
        quelle: [k[12], k[13], k[14], k[15]],
        ziel: [k[16], k[17], k[18], k[19]],
        proto: k[9],
        inhalt,
        ende,
    })
}
