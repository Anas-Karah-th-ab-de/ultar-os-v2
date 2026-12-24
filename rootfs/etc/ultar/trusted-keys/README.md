# Vertrauenswürdige Herausgeber-Schlüssel (Ultar-Store)

Hier liegen die ÖFFENTLICHEN ed25519-Schlüssel (hex, eine Zeile je Datei, Endung .ed25519), gegen die
das Gerät App-Signaturen prüft. Nur Pakete, die mit einem dieser Schlüssel signiert sind, lassen sich
installieren. Fehlt jeder Schlüssel, wird jede Installation abgelehnt.

Schlüssel erzeugen (auf dem Server/Entwicklerrechner, privaten Teil GEHEIM halten):
    upkg-keygen
Öffentlichen Teil hier als z. B. kmcodecraft.ed25519 ablegen; mit dem privaten Teil signiert
`upkg-sign` die .uap-Pakete. Wechselt ein Herausgeber den Schlüssel, unterschreibt der alte die Übergabe
(`upkg-handover`); sie liegt hier als <herausgeber>.handover, sonst gelten seine Apps als andere Apps.
 Siehe devices/a30/docs/A30-APP-PAKET.md (removed 2026-12-14, git history).
