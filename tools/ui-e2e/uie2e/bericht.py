"""The report of a run as Markdown next to its pictures."""

from datetime import datetime, timezone


def _zelle(t):
    return str(t).replace("|", "\\|").replace("\n", " ")


def bericht(ergebnisse, geraet, faehig, titel="Stufe 4 – Gerät"):
    """Markdown text: summary table, then each scenario with its steps and pictures."""
    jetzt = datetime.now(timezone.utc).strftime("%Y-%m-%d %H:%M UTC")
    z = [f"# {titel}", "",
         f"Gerät: `{geraet}` · Lauf: {jetzt}",
         f"Fähigkeiten des Abbilds: {', '.join(sorted(faehig))}", "",
         "| Szenario | Titel | Ergebnis | Grund |", "|---|---|---|---|"]
    for e in ergebnisse:
        sz = e.szenario
        z.append(f"| {sz['id']} | {_zelle(sz['titel'])} | {e.status} | {_zelle(e.grund)} |")
    for e in ergebnisse:
        if not e.zeilen:
            continue
        sz = e.szenario
        z += ["", f"## {sz['id']} – {sz['titel']}", "",
              f"*Gegeben* {sz['gegeben']} *Wenn* {sz['wenn']} *Dann* {sz['dann']}", "",
              f"Ergebnis: **{e.status}**", "",
              "| # | Schritt | Status | Befund |", "|---|---|---|---|"]
        bilder = []
        for nr, aktion, status, detail, bild in e.zeilen:
            nr_t = "zurück" if nr >= 990 else f"Aufr. {nr - 900}" if nr >= 900 else str(nr)
            z.append(f"| {nr_t} | {_zelle(aktion)} | {status} | {_zelle(detail)} |")
            if bild:
                bilder.append(bild)
        z.append("")
        z += [f"![{b}]({b})" for b in bilder]
    return "\n".join(z) + "\n"
