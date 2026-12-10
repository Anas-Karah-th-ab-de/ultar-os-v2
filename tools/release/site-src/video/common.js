'use strict';
// Shared by the animations in this folder (verbund.html, werkstatt.html): language, the 1280 x 720 stage,
// easing, element helpers, captions, the laptop and the end card. Each page defines its texts T[lang] and
// window.render(t); render.js draws every frame with it.

const LANG = new URLSearchParams(location.search).get('lang') || 'de';
const RTL = LANG === 'ar';
const W = 1280;
const st = document.getElementById('st');
st.dir = RTL ? 'rtl' : 'ltr';
document.documentElement.lang = LANG;

// ---- timing
const clamp = (v, a = 0, b = 1) => Math.max(a, Math.min(b, v));
const ease = x => x < .5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2;
const p = (t, a, b) => ease(clamp((t - a) / (b - a)));          // eased progress from a to b
const lin = (t, a, b) => clamp((t - a) / (b - a));              // linear progress
const win = (t, a, b, f = .35) => Math.min(p(t, a, a + f), 1 - p(t, b - f, b));  // in over [a, a+f], out over [b-f, b]
const lerp = (a, b, k) => a + (b - a) * k;

// ---- elements; x is mirrored for right-to-left inside a parent of width pw
const X = (x, w = 0) => RTL ? W - x - w : x;
function el(parent, cls, html, x, y, w, h, pw = W) {
  const e = document.createElement('div');
  e.className = 'a ' + (cls || '');
  if (html) e.innerHTML = html;
  if (x !== undefined) { e.style.left = (RTL ? pw - x - (w || 0) : x) + 'px'; e.style.top = y + 'px'; }
  if (w) e.style.width = w + 'px';
  if (h) e.style.height = h + 'px';
  parent.appendChild(e);
  return e;
}
const set = (e, o, tf) => { e.style.opacity = o; if (tf !== undefined) e.style.transform = tf; };
const at = (e, x, y) => { e.style.left = x + 'px'; e.style.top = y + 'px'; };
const esc = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;');
const CHECK = '<svg width="9" height="8" viewBox="0 0 9 8" style="vertical-align:0"><path d="M1 4.2 L3.4 6.5 L8 1.3" stroke="currentColor" stroke-width="1.6" fill="none"/></svg>';
const LOCK = '<svg width="8" height="9" viewBox="0 0 8 9" style="vertical-align:0"><rect x="1" y="4" width="6" height="4.6" rx="1" fill="currentColor"/><path d="M2.3 4V2.8a1.7 1.7 0 0 1 3.4 0V4" stroke="currentColor" stroke-width="1.1" fill="none"/></svg>';

// ---- captions: [number or '', heading, line]
function caption(c) {
  const e = el(st, 'cap', `<h1>${c[0] ? `<b>${c[0]}</b>` : ''}${esc(c[1])}</h1><p>${esc(c[2])}</p>`);
  e.style.top = '34px';
  return e;
}
// shows caption i during spans[i] = [from, to]
function showCaptions(caps, spans, t) {
  caps.forEach((c, i) => set(c, win(t, spans[i][0], spans[i][1], .3), `translateY(${(1 - p(t, spans[i][0], spans[i][0] + .4)) * 10}px)`));
}

// ---- a laptop: screen of w x h at x, y with the desktop's wallpaper and bar; returns the whole and the screen
function laptop(x, y, w, h) {
  const whole = el(st, '', '', 0, 0, W, 720);
  whole.style.left = '0';
  el(whole, 'bezel', '', x - 12, y - 12, w + 24, h + 24).style.borderRadius = '14px';
  el(whole, 'base', '', x - 70, y + h + 12, w + 140, 18);
  const screen = el(whole, 'scr', '', x, y, w, h);
  screen.style.borderRadius = '4px';
  el(screen, 'wall', '<img src="../../site/img/logo.png" alt="" style="position:absolute;left:50%;top:44%;height:46px;transform:translate(-50%,-50%);opacity:.9">');
  el(screen, 'bar', '<i></i><i></i><i class="g"></i><i></i><i></i><i></i><i></i><span dir="ltr">16:52</span>');
  return { whole, screen };
}

// ---- the end card: logo, title, chips, an honest status line, the address
function endCard(title, chips, status) {
  const e = el(st, 'end', `<img src="../../site/img/logo.png" alt=""><h2>${esc(title)}</h2>
    <div class="chips">${chips.map(c => `<span>${esc(c)}</span>`).join('')}</div>
    <p>${esc(status)}</p><div class="url">ultar.code-craft.tech</div>`);
  e.style.top = '190px';
  return e;
}

// ---- start: fonts and pictures loaded, then the frame given by ?t=
function start() {
  window.ready = document.fonts.ready.then(() => Promise.all(Array.from(document.images).map(img =>
    img.complete ? null : new Promise(r => { img.onload = r; img.onerror = r; }))));
  window.render(+(new URLSearchParams(location.search).get('t') || 0));
}
