# Prüfmodus für eigene Anwendungen (ultar-apptestd, OFFEN-PLAN 5.16): die Frage an einen Verwalter, warum
# eine Prüfung nicht beginnt, wie sie endete, was gefunden wurde und was hilft, die Entscheidungen des
# Tors. Arabisch ist die Vorlage.
apptest.ask = {arg0} prüfen – höchstens {arg1 ->
    [one] 1 Anfrage
   *[other] {arg1} Anfragen
} je Sekunde, {arg2} insgesamt, {arg3 ->
    [one] 1 Minute
   *[other] {arg3} Minuten
} lang. Bestätige nur, was dir gehört oder was du im Auftrag des Besitzers prüfst
apptest.refused.busy = Es läuft schon eine Prüfung
apptest.refused.person = Niemand ist angemeldet
apptest.refused.none = Es ist keine Anwendung genannt
apptest.refused.address = „{arg0}“ ist keine Adresse einer Anwendung, wie https://shop.example oder http://127.0.0.1:8080
apptest.refused.ports = „{arg0}“ sind keine Anschlüsse, wie 22,8000-8009
apptest.refused.unknown = „{arg0}“ führt nirgendwohin
apptest.refused.never = „{arg0}“ führt zu einer Adresse, die nie geprüft wird
apptest.refused.limits = Das ist mehr, als eine Prüfung darf
apptest.refused.unusable = Der Prüfmodus läuft auf diesem Gerät nicht
apptest.end.done = Die Prüfung ist fertig
apptest.end.stopped = Die Prüfung wurde angehalten
apptest.end.declined = Die Prüfung wurde nicht bestätigt
apptest.end.over = Die bestätigte Zeit war um
apptest.end.used_up = Die bestätigte Zahl der Anfragen war aufgebraucht
apptest.end.failed = Die Prüfung brach ab
apptest.found.port = Anschluss {arg0} ist offen: {arg1}
apptest.found.service = Anschluss {arg0} ist im Netz offen: {arg1}
apptest.found.silent = Keine Antwort an Anschluss {arg0}
apptest.found.version = Verrät ihre Software: {arg0}
apptest.found.plain = Die Verbindung ist nicht verschlüsselt
apptest.found.password_plain = Ein Kennwort wird auf einer unverschlüsselten Seite verlangt
apptest.found.tls = Es kam keine verschlüsselte Verbindung zustande
apptest.found.cert_time = Das Zertifikat gilt heute nicht
apptest.found.cert_soon = Das Zertifikat läuft in den nächsten zwei Wochen ab
apptest.found.cert_name = Das Zertifikat gilt für einen anderen Namen
apptest.found.cert_issuer = Das Zertifikat stammt von keiner bekannten Stelle
apptest.found.headers = Es fehlen Schutzangaben: {arg0}
apptest.found.cookie = Dem Cookie {arg0} fehlt {arg1}
apptest.found.trace = Schickt Anfragen unverändert zurück (TRACE)
apptest.found.exposed = Jeder kann {arg0} lesen
apptest.found.listing = Zeigt die Dateien eines Ordners
apptest.found.details = Eine Fehlerseite zeigt das Innere des Programms
apptest.found.cors = Jede andere Seite darf Antworten für angemeldete Personen lesen
apptest.found.unproven = Steht im Internet und zeigt deinen Code noch nicht
apptest.found.leads_out = Führt zu {arg0}, und das ist nicht bestätigt
apptest.advice.port = Schließe ihn, wenn ihn von außen niemand braucht
apptest.advice.service = Lass den Dienst nur auf seinem eigenen Rechner antworten (127.0.0.1) oder setze eine Firewall davor
apptest.advice.silent = Prüfe, ob die Anwendung läuft und der Anschluss stimmt
apptest.advice.version = Schalte die Versionsangabe im Server ab: sie zeigt, welche bekannten Lücken sich lohnen
apptest.advice.plain = Biete https an und leite jede http-Adresse dorthin
apptest.advice.tls = Biete an diesem Anschluss TLS 1.2 oder 1.3 an
apptest.advice.cert = Lass das Zertifikat neu ausstellen – für diesen Namen, von einer bekannten Stelle, rechtzeitig
apptest.advice.headers = Schicke diese Kopfzeilen mit jeder Seite
apptest.advice.cookie = Setze Secure, HttpOnly und SameSite beim Anlegen des Cookies
apptest.advice.trace = Schalte die Methode TRACE im Server ab
apptest.advice.exposed = Nimm die Datei aus dem Webordner und ändere jedes Kennwort und jeden Schlüssel darin
apptest.advice.listing = Schalte die Ordneransicht im Server ab
apptest.advice.details = Zeige Besuchern eine schlichte Fehlerseite und schreibe Einzelheiten in ein Protokoll
apptest.advice.cors = Nenne die Seiten, die Antworten lesen dürfen, statt jeden Frager zu wiederholen
apptest.advice.unproven = Lege dort die Datei {arg0} mit dem Inhalt {arg1} an und starte die Prüfung neu
apptest.advice.leads_out = Nenne sie als eigene Anwendung, wenn sie dir gehört
apptest.service.web = Webserver
apptest.service.unknown = unbekannter Dienst
apptest.went.allowed = erlaubt, zu {arg0}
apptest.went.moved = Weiterleitung erlaubt
apptest.went.stopped = angehalten
apptest.went.over = abgelehnt: die Zeit war um
apptest.went.used_up = abgelehnt: keine Anfragen mehr übrig
apptest.went.unreadable = abgelehnt: keine lesbare Adresse
apptest.went.host = abgelehnt: dieser Name ist nicht bestätigt
apptest.went.port = abgelehnt: dieser Anschluss ist nicht bestätigt
apptest.went.address = abgelehnt: der Name führt zu einer Adresse, die nicht bestätigt ist
apptest.went.redirects = abgelehnt: zu viele Weiterleitungen
apptest.went.refused = abgelehnt
