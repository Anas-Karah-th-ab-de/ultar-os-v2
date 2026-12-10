// Renders verbund.html into site/media/verbund-{ar,en,de}.mp4 and .webm, and a poster .webp per language.
//
//   node tools/release/site-src/video/render.js [ar en de]
//
// Needs Playwright with Chromium and ffmpeg (libx264, libwebp). Every frame is drawn by the page's
// render(t) – no screen recording, so the result is the same on every machine.
const { chromium } = require('playwright');
const { execFileSync } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

const HERE = __dirname;
const OUT = path.resolve(HERE, '../../site/media');
const FPS = 30;
const POSTER_T = 13.6;           // the question on the laptop, the link between the devices

(async () => {
  const langs = process.argv.slice(2).length ? process.argv.slice(2) : ['ar', 'en', 'de'];
  fs.mkdirSync(OUT, { recursive: true });
  const browser = await chromium.launch();
  for (const lang of langs) {
    const page = await browser.newPage({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1.5 });
    page.on('pageerror', e => { throw e; });
    await page.goto('file://' + path.join(HERE, 'verbund.html') + '?lang=' + lang);
    await page.evaluate(() => window.ready);
    const dur = await page.evaluate(() => window.DUR);
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'verbund-' + lang + '-'));
    const n = Math.round(dur * FPS);
    for (let i = 0; i < n; i++) {
      await page.evaluate(t => window.render(t), i / FPS);
      await page.screenshot({ path: path.join(tmp, String(i).padStart(5, '0') + '.png') });
    }
    await page.evaluate(t => window.render(t), POSTER_T);
    await page.screenshot({ path: path.join(tmp, 'poster.png') });
    await page.close();
    const mp4 = path.join(OUT, `verbund-${lang}.mp4`);
    execFileSync('ffmpeg', ['-y', '-loglevel', 'error', '-framerate', String(FPS), '-i', path.join(tmp, '%05d.png'),
      '-c:v', 'libx264', '-preset', 'slow', '-crf', '20', '-tune', 'animation', '-pix_fmt', 'yuv420p',
      '-movflags', '+faststart', '-an', mp4]);
    // VP9 as well: browsers without H.264 (e.g. open-source Chromium builds) play this one
    const webm = path.join(OUT, `verbund-${lang}.webm`);
    execFileSync('ffmpeg', ['-y', '-loglevel', 'error', '-framerate', String(FPS), '-i', path.join(tmp, '%05d.png'),
      '-c:v', 'libvpx-vp9', '-crf', '33', '-b:v', '0', '-row-mt', '1', '-deadline', 'good', '-cpu-used', '2',
      '-pix_fmt', 'yuv420p', '-an', webm]);
    execFileSync('ffmpeg', ['-y', '-loglevel', 'error', '-i', path.join(tmp, 'poster.png'), '-vf', 'scale=1280:-1',
      '-quality', '82', path.join(OUT, `verbund-${lang}.webp`)]);
    fs.rmSync(tmp, { recursive: true, force: true });
    const mb = f => (fs.statSync(f).size / 1e6).toFixed(1) + ' MB';
    console.log(`VIDEO: ${lang} ${n} frames -> ${path.relative(process.cwd(), mp4)} (${mb(mp4)}), .webm (${mb(webm)})`);
  }
  await browser.close();
})();
