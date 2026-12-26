# Entwurf: Text aus dem Kamerabild am Handy (5.2b). Der Inhaber wünscht hier eine Änderung (25.12.2026).
from actions import ACTIONS
from gen import *
from b8 import statusbar, gesturebar, screen, apptitle, PW, PH
from b9 import bottom_sheet, tall
from b19 import cam_modes, viewfinder, said, centre, shutter, zoom, line as cam_line
from b20 import found, sheet, tone

board = boards_of(3)
ACTIONS.update({
    'camera.finish': ('Saves the pages as one PDF; their words lie invisibly over the pictures.', 'OFFEN-PLAN 5.7'),
})


@board('5.2b')
def CompactCameraText():
    begin_('CompactCameraText')
    orders = button('التعرّف على النص', 'camera.text') + button('حفظ كملف PDF', 'camera.finish', 'primary')
    body = centre(cam_modes('doc')) + viewfinder(sheet()) + centre(zoom() + tone('ألوان')) + said('صفحة واحدة في المستند') + centre(orders) + cam_line('', shutter('photo', 'مسح الصفحة'), '')
    title = 'النص على الورقة'
    card_ = bottom_sheet(title, h2(title, f20) + found() + tall('نسخ الكل', 'text.copy', 'primary') + tall('نسخ كجدول', 'text.table') + tall('إغلاق', 'text.close'))
    done_('الهاتف – الكاميرا: النص على الورقة', PW, PH, statusbar() + screen(apptitle('الكاميرا') + body) + gesturebar() + card_,
          'Kamera am Handy, Dokument · dunkel · Arabisch: „Text erkennen“ liest das Blatt, das die Kamera gerade zeigt, und legt den Text in ein Blatt von unten')
