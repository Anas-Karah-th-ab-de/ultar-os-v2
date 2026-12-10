//! virtio split virtqueue: was das Gerät im *used ring* meldet.
//!
//! Das Gerät schreibt `used.idx` und je Abschluss `(id, len)`. Geglaubt wird nur, was zu einer
//! angebotenen, noch offenen Anfrage passt: der Kopf muss im Ring liegen und gerade beim Gerät sein
//! (kein doppelter, kein erfundener Abschluss), die Länge darf die beschreibbaren Puffer der Kette nicht
//! übersteigen, und `used.idx` darf nicht mehr als `size` Einträge vor dem zuletzt gelesenen stehen.

/// Warum ein Eintrag oder Zustand verworfen wurde.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    /// `used.idx` steht mehr als die Ringgröße vor dem zuletzt gelesenen Eintrag.
    IndexJump,
    /// Kopf außerhalb des Rings oder nicht beim Gerät (nie angeboten oder schon abgeholt).
    Head,
    /// Gemeldete Länge größer als die beschreibbaren Puffer der Kette.
    Length,
}

/// Zahl neu gemeldeter Einträge; mehr als `size` kann ein ehrliches Gerät nicht melden.
pub fn pending(used_idx: u16, last: u16, size: u16) -> Result<u16, Bad> {
    let n = used_idx.wrapping_sub(last);
    if n > size {
        return Err(Bad::IndexJump);
    }
    Ok(n)
}

/// Buchführung je Kopf: `Some(beschreibbare Bytes)` solange die Kette beim Gerät ist.
pub struct Offen<'a> {
    slots: &'a mut [Option<u32>],
}

impl<'a> Offen<'a> {
    /// Über die Tabelle des Rings (eine Stelle je Deskriptor).
    pub fn new(slots: &'a mut [Option<u32>]) -> Self {
        Offen { slots }
    }

    /// Kette mit Kopf `head` wird dem Gerät angeboten (`writable` = Summe der beschreibbaren Puffer).
    /// Ein Kopf außerhalb der Tabelle wird ignoriert (der Treiber vergibt ihn selbst, das wäre ein
    /// Fehler im Kern, nicht im Gerät).
    pub fn offer(&mut self, head: u16, writable: u32) {
        if let Some(s) = self.slots.get_mut(head as usize) {
            *s = Some(writable);
        }
    }

    /// Abschluss `(id, len)` aus dem used ring annehmen: liefert `(Kopf, Länge)` oder den Grund der
    /// Ablehnung. Ein angenommener Kopf gilt danach als zurückgegeben.
    pub fn take(&mut self, id: u32, len: u32) -> Result<(u16, u32), Bad> {
        let slot = usize::try_from(id)
            .ok()
            .and_then(|i| self.slots.get_mut(i))
            .ok_or(Bad::Head)?;
        let writable = slot.ok_or(Bad::Head)?;
        if len > writable {
            // Kette trotzdem zurücknehmen: das Gerät hat sie abgegeben, nur die Länge ist falsch
            *slot = None;
            return Err(Bad::Length);
        }
        *slot = None;
        Ok((id as u16, len))
    }

    /// Ist die Kette mit Kopf `head` gerade beim Gerät?
    pub fn is_out(&self, head: u16) -> bool {
        matches!(self.slots.get(head as usize), Some(Some(_)))
    }
}
