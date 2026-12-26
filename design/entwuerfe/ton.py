# Entwurf: „Automatisch“ beim Ausgabegerät (4.12), wie beim Mikrofon.
from actions import ACTIONS
from gen import *
from b28 import area, done_, pick, st

board = boards_of(7)
ACTIONS.update({
    'sound.output': ('Where everything is heard. “Automatic” leaves it to the system: the computer itself, or a monitor while nobody would hear that.', 'OFFEN-PLAN 4.12'),
    'sound.volume': ('The volume of the output in use; every output keeps its own.', 'OFFEN-PLAN 4.12'),
    'sound.mute': ('Silences the output in use.', 'OFFEN-PLAN 4.12'),
    'sound.input': ('The microphone apps record from; “Automatic” names the one it took.', 'OFFEN-PLAN 4.1a'),
})


@board('4.12')
def SettingsSoundOutput():
    begin_('SettingsSoundOutput')
    auto = st('sound.mic.auto.now', device='DisplayPort: VX3218')
    output = (pick(st('sound.device'), '', auto, 'sound.output')
              + row(st('status.sound.volume'), '', slider(st('status.sound.volume'), 70, 'sound.volume', width=g(56)))
              + row(st('sound.mute'), '', switch(False, st('sound.mute'), 'sound.mute'), True))
    mic = st('sound.mic.auto.now', device=L('منفذ الميكروفون', 'Microphone socket'))
    done_('Ultar OS – ' + st('sound.output'), area('volume', h1(L('الصوت', 'Sound')), card(cardhead(st('sound.output')) + output),
          card(cardhead(st('sound.input'), st('sound.input.sub')) + pick(st('sound.mic'), '', mic, 'sound.input', True))),
          'Einstellungen › Ton · dunkel · Arabisch: „Automatisch“ ist beim Ausgabegerät der erste Eintrag, wie beim Mikrofon, und nennt das Gerät, das gerade spielt; ohne Kopfhörer und ohne eigene Lautsprecher ist das der Bildschirm')
