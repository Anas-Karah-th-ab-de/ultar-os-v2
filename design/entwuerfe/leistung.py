# Entwurf: die Leistungsseite der Aufgaben-App (11.22).
from gen import *
from b23 import meters, muted, views

MW = 240      # mittel (Fenster 960 breit)
board = boards_of(5)


@board('11.22')
def TasksPerformance():
    begin_('TasksPerformance')
    cards = meters(416)
    rows = ''.join(f'<div style="display: flex; gap: {s3}">{a}{b}</div>' for a, b in zip(cards[::2], cards[1::2]))
    page = f'<div style="padding: {s3}; display: flex; flex-direction: column; gap: {s3}">{rows}{muted("يعمل منذ 3 س 12 د")}</div>'
    done_('المهام', MW, 200, appwindow('المهام', f'<div style="flex: 1; min-width: 0; display: flex; flex-direction: column">{views()}{page}</div>'),
          'Aufgaben, Leistung · dunkel · Arabisch: je Messwert eine Karte mit den letzten zwei Minuten; zwei Ströme (Netz, Platte) stehen über und unter der Grundlinie, die Seite unterscheidet sie, nicht nur die Farbe')
