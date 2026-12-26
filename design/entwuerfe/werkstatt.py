# Entwurf: die Datensicherung einrichten (11.23 b).
from actions import ACTIONS
from gen import *
from b21 import MW, areas, column, end

board = boards_of(4)
ACTIONS.update({
    'backup.place': ('Chooses the drive the backup goes to. Listed are the drives of the person that can be written: first the ones that can be pulled out, the one with the most room is chosen already; a built-in disk is chosen only by the person. One with too little room says so and cannot be chosen; one that is put in appears by itself.', 'OFFEN-PLAN 11.23'),
    'backup.words': ('The passphrase of the backup, at least 10 characters. The device keeps the key, never the passphrase.', 'OFFEN-PLAN 11.23'),
    'backup.again': ('The passphrase once more; a difference is said below the field.', 'OFFEN-PLAN 11.23'),
    'backup.go': ('Makes the backup and its first version.', 'OFFEN-PLAN 11.23'),
})


@board('11.23')
def BackupSetup():
    begin_('BackupSetup', 'light', False)
    drives = radiogroup('Drive', radiocard('STICK', '27.4 GB free', True, 'backup.place', grow=False)
                        + radiocard('USB drive 8.0 GB', 'Too small: 7.2 GB free, 12.6 GB needed', False, 'backup.place', grow=False, off=True), column=True)
    done_('Backup', MW, 248, column(h2('Set up a backup', f20) + h2('Drive', f14) + drives + areas() + field('Passphrase', 'backup.words', value='••••', kind='password', state='error', error='At least 10 characters')
          + field('Passphrase again', 'backup.again', kind='password') + sub('A few words you can remember work best. You will not need them again on this device, but on any other one.')
          + hint('warn', 'Without the passphrase the backup is lost', 'Nobody can reset it. Write it down and keep it apart from the drive.')
          + end(button('Back', 'backup.back'), button('Create and back up', 'backup.go', 'primary'))),
          'Datensicherung · hell · Englisch: Laufwerk, Bereiche und Passphrase, zweimal; erst was sich abziehen lässt, das mit dem meisten Platz ist gewählt; was nicht reicht, sagt es und ist nicht wählbar; Startpartitionen und Platten anderer Systeme stehen nicht da')
