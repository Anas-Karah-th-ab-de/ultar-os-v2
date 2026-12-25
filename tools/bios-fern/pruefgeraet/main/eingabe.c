// Befehle für Tastatur und Maus, wie sie die Brücke seit dem 12.12.2026 kennt (US-Belegung)
#include "pruefgeraet.h"
#include "class/hid/hid.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include <stdlib.h>
#include <string.h>

static const uint8_t ASCII[128][2] = { HID_ASCII_TO_KEYCODE };

typedef struct { uint8_t mod, taste; } taste_t;

static taste_t taste(const char *n, size_t l) {
  static const struct { const char *name; uint8_t mod, taste; } NAMEN[] = {
    {"enter", 0, HID_KEY_ENTER}, {"esc", 0, HID_KEY_ESCAPE}, {"tab", 0, HID_KEY_TAB}, {"bs", 0, HID_KEY_BACKSPACE},
    {"ctrl", KEYBOARD_MODIFIER_LEFTCTRL, 0}, {"alt", KEYBOARD_MODIFIER_LEFTALT, 0}, {"shift", KEYBOARD_MODIFIER_LEFTSHIFT, 0},
    {"super", KEYBOARD_MODIFIER_LEFTGUI, 0}, {"up", 0, HID_KEY_ARROW_UP}, {"down", 0, HID_KEY_ARROW_DOWN},
    {"left", 0, HID_KEY_ARROW_LEFT}, {"right", 0, HID_KEY_ARROW_RIGHT}, {"del", 0, HID_KEY_DELETE}, {"space", 0, HID_KEY_SPACE},
    {"home", 0, HID_KEY_HOME}, {"end", 0, HID_KEY_END}, {"pgup", 0, HID_KEY_PAGE_UP}, {"pgdn", 0, HID_KEY_PAGE_DOWN},
  };
  for (size_t i = 0; i < sizeof NAMEN / sizeof *NAMEN; i++)
    if (strlen(NAMEN[i].name) == l && !memcmp(NAMEN[i].name, n, l)) return (taste_t){NAMEN[i].mod, NAMEN[i].taste};
  if (l > 1 && n[0] == 'f') {
    int f = atoi(n + 1);
    if (f >= 1 && f <= 12) return (taste_t){0, HID_KEY_F1 + f - 1};
  }
  if (l != 1 || (uint8_t)n[0] > 127) return (taste_t){0, 0};
  const uint8_t *a = ASCII[(uint8_t)n[0]];
  return (taste_t){a[0] ? KEYBOARD_MODIFIER_LEFTSHIFT : 0, a[1]};
}

static bool tasten(sende_t senden, uint8_t mod, const uint8_t t[6]) {
  uint8_t b[8] = {mod};
  if (t) memcpy(b + 2, t, 6);
  return senden(ID_TASTEN, b, sizeof b);
}

static bool maus(sende_t senden, uint8_t knopf, int dx, int dy, int rad) {
  uint8_t b[5] = {knopf, (uint8_t)dx, (uint8_t)dy, (uint8_t)rad, 0};
  return senden(ID_MAUS, b, sizeof b);
}

static bool klick(sende_t senden, uint8_t knopf) {
  bool ok = maus(senden, knopf, 0, 0, 0);
  vTaskDelay(pdMS_TO_TICKS(20));
  return maus(senden, 0, 0, 0, 0) && ok;
}

static int grenze(long v) { return v > 127 ? 127 : v < -127 ? -127 : (int)v; }

bool eingabe(sende_t senden, char befehl, const char *rest) {
  bool ok = true;
  switch (befehl) {
  case 'T':
    for (; *rest && ok; rest++) {
      taste_t t = taste(rest, 1);
      if (!t.taste) continue;
      ok = tasten(senden, t.mod, (uint8_t[6]){t.taste}) && tasten(senden, 0, NULL);
    }
    return ok;
  case 'K': {
    uint8_t mod = 0, t[6] = {0};
    size_t n = 0;
    while (*rest) {
      size_t l = rest[0] == '+' ? 1 : strcspn(rest, "+");
      taste_t k = taste(rest, l);
      mod |= k.mod;
      if (k.taste && n < sizeof t) t[n++] = k.taste;
      ok = tasten(senden, mod, t) && ok;
      rest += l;
      if (*rest == '+') rest++;
    }
    vTaskDelay(pdMS_TO_TICKS(60));
    return tasten(senden, 0, NULL) && ok;
  }
  case 'M': {
    char *weiter;
    long x = strtol(rest, &weiter, 10), y = strtol(weiter, NULL, 10);
    while ((x || y) && ok) {
      int dx = grenze(x), dy = grenze(y);
      ok = maus(senden, 0, dx, dy, 0);
      x -= dx, y -= dy;
      vTaskDelay(pdMS_TO_TICKS(5));
    }
    return ok;
  }
  case 'C': return klick(senden, *rest == 'r' ? MOUSE_BUTTON_RIGHT : MOUSE_BUTTON_LEFT);
  case 'D':
    ok = klick(senden, MOUSE_BUTTON_LEFT);
    vTaskDelay(pdMS_TO_TICKS(80));
    return klick(senden, MOUSE_BUTTON_LEFT) && ok;
  case 'W': return maus(senden, 0, 0, 0, grenze(atol(rest)));
  }
  return false;
}
