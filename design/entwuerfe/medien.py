# Entwurf: eine Tabelle mit mehr Zeilen oder Spalten, als ein Blatt zeigt (9.14).
from actions import ACTIONS
from gen import *
from b17 import MH, MW, STOCK, bar, cells, column

board = boards_of(1)
ACTIONS.update({
    'sheet.beyond.ok': ('Closes the notice (Enter, Escape): the file has more rows or columns than a sheet shows. Nothing is lost; saved as CSV it keeps them.', 'OFFEN-PLAN 9.14'),
})


@board('9.14')
def SheetBeyond():
    begin_('SheetBeyond')
    said = 'عدد الصفوف في الملف: 1,048,578، وعدد الأعمدة: 2. أقصى ما تعرضه الورقة: 1,048,576 من الصفوف و16,384 من الأعمدة، ولا ترى الصيغ ما بعد ذلك. الحفظ كملف CSV يُبقي كل شيء.'
    ask = dialog('لا يظهر كل شيء', said, button('فهمت', 'sheet.beyond.ok', 'primary'))
    done_('الجداول', MW, MH, appwindow('kunden.csv – الجداول', column(bar(tx('kunden.csv')), cells(5, STOCK)), overlay=ask),
          'Tabelle · dunkel · Arabisch: eine CSV mit mehr Zeilen oder Spalten, als ein Blatt zeigt; der Hinweis kommt einmal beim Öffnen')
