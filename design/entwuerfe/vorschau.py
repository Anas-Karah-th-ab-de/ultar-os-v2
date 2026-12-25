#!/usr/bin/env python3
"""Rendert jede Tafel (design/entwuerfe/project/*.dc.html) headless zu
design/entwuerfe/vorschau/<Tafel>.png – mit einem Band (Status aus dem Titel der Tafel) über der Tafel.
Schriften aus assets/fonts (kein Netz). Aufruf: python3 design/entwuerfe/vorschau.py [--chrome /usr/bin/google-chrome] [Tafel …]
(mit Namen nur diese Tafeln, sonst alle).
Braucht: python3 + playwright (pip), Chrome/Chromium; Pillow wahlweise (verkleinert die Bilder auf 256 Farben)."""
import argparse, pathlib, sys
sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent.parent
sys.path.insert(0, str(REPO / 'tools' / 'design-conformance'))
from board_inventory import font_css

BAND_JS = r"""(text) => {
  const root = document.querySelector('div[dir]');
  const wrap = document.createElement('div'); wrap.id = 'entwurf';
  wrap.style.cssText = 'display:inline-block;background:#11151B';
  const band = document.createElement('div');
  band.textContent = text;
  band.style.cssText = 'font:600 18px "Noto Sans",sans-serif;color:#11151B;background:' + (text.toUpperCase().startsWith('ENTWURF') ? '#E8B84A' : '#7BC48A') + ';padding:10px 16px;direction:ltr;box-sizing:border-box;width:' + root.offsetWidth + 'px';
  root.parentNode.insertBefore(wrap, root); wrap.appendChild(band); wrap.appendChild(root);
}"""

def main():
    ap = argparse.ArgumentParser(); ap.add_argument('--chrome', default='/usr/bin/google-chrome'); ap.add_argument('tafel', nargs='*'); a = ap.parse_args()
    from playwright.sync_api import sync_playwright
    out = HERE / 'vorschau'; out.mkdir(exist_ok=True)
    css = font_css(REPO)
    try:
        from PIL import Image
    except ImportError:
        Image = None
    n = 0
    with sync_playwright() as p:
        br = p.chromium.launch(executable_path=a.chrome, args=['--font-render-hinting=none', '--disable-lcd-text'])
        for f in sorted((HERE / 'project').glob('*.dc.html')):
            name = f.name.split('.')[0]
            if a.tafel and name not in a.tafel:
                continue
            pg = br.new_page(viewport={'width': 1600, 'height': 1000}, device_scale_factor=1)
            pg.route('**/*', lambda r: r.abort() if r.request.url.startswith('http') else r.continue_())
            pg.goto(f.as_uri())
            if css:
                pg.add_style_tag(content=css)
            title = pg.title()
            pg.evaluate(BAND_JS, title)
            pg.wait_for_timeout(300)
            png = out / f'{name}.png'
            pg.locator('#entwurf').screenshot(path=str(png))
            pg.close()
            if Image:
                Image.open(png).convert('RGB').quantize(256).save(png, optimize=True)
            n += 1
        br.close()
    print(f'vorschau: {n} Bilder in {out}')

if __name__ == '__main__':
    main()
