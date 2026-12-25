// Ton am USB (USB Audio 1.0, 16 bit). Kamera (Art 1, 2): ein Mikrofon, 16 kHz, ein Kanal. Headset (Art 3): Kopfhörer, 48 kHz, zwei Kanäle, und ein
// Mikrofon, 48 kHz, ein Kanal. Solange jemand aufnimmt, liefert das Mikrofon einen Dauerton: daran sieht man in der Aufnahme, dass der Ton wirklich
// von diesem Gerät kommt. Was im Kopfhörer ankommt, wird gemessen. Befehle, jeweils nach „TON “:
//   HZ <20-7000>    Höhe des Dauertons (ab Werk 440)
//   STAND           ob gespielt und aufgenommen wird; Pegel links und rechts (dBFS), Höhe des Tons und Millisekunden ohne Ton in der letzten halben
//                   Sekunde (die Höhe stimmt auch, wenn der Ton Aussetzer hat), dazu alle Aussetzer seit dem Anfang des Tons
#include "pruefgeraet.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "tusb.h"
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { LAUT = 8000, WELLE = 1024, STUECK = 48, VORAUS_US = 8000, HOEREN_HZ = 48000, FENSTER = HOEREN_HZ / 2, SCHWELLE = 64, STILL_US = 200000 };
enum { LANG = HOEREN_HZ / 20, PAUSE = HOEREN_HZ / 1000 };   // längste Schwingung (20 Hz); ab 1 ms ohne Ausschlag ist es ein Aussetzer

static volatile bool nimmt_auf, spielt;
static volatile int ton_hz = 440;

// über ein Fenster gesammelt: Leistung je Kanal, wie lang jede Schwingung dauerte (links: von einem Durchgang durch null nach oben zum nächsten, mit
// etwas Abstand gegen Rauschen) und wie lange nichts zu hören war
static struct { double summe[2]; int bilder, still, schwingungen; uint16_t dauer[LANG + 1]; } sammeln;
static struct { int seit, ruhig; bool unten; } links;   // seit dem letzten Durchgang, seit dem letzten Ausschlag: laufen über die Fenster weiter
static volatile struct { float links, rechts, hz; int still; int64_t wann; } gehoert;
static volatile uint32_t bilder_gesamt, aussetzer;

static int rate(void) { return usb_jetzt() == HEADSET ? HOEREN_HZ : 16000; }

bool tud_audio_set_itf_cb(uint8_t anschluss, tusb_control_request_t const *r) {
  const bool an = tu_u16_low(r->wValue) != 0;
  if (usb_jetzt() == HEADSET && tu_u16_low(r->wIndex) == HEADSET_HOEREN) spielt = an, aussetzer = 0;
  else nimmt_auf = an;
  return true;
}

bool tud_audio_set_itf_close_ep_cb(uint8_t anschluss, tusb_control_request_t const *r) {
  if (usb_jetzt() == HEADSET && tu_u16_low(r->wIndex) == HEADSET_HOEREN) spielt = false;
  else nimmt_auf = false;
  return true;
}

static float dbfs(double summe, int n) { return summe > 0 ? 10 * log10f((float)(summe / n / (32768.0 * 32768.0))) : -99; }

// die mittlere Schwingung zählt und was ihr bis auf ein Zehntel gleicht: ein Aussetzer verlängert eine einzelne, die Höhe bleibt
static float hoehe(void) {
  int mitte = 0, n = 0;
  for (int davor = 0; mitte < LANG && 2 * (davor += sammeln.dauer[mitte]) < sammeln.schwingungen; mitte++) {}
  const int breite = mitte / 10 > 1 ? mitte / 10 : 1;
  double summe = 0;
  for (int i = mitte > breite ? mitte - breite : 0; i <= mitte + breite && i <= LANG; i++) summe += (double)i * sammeln.dauer[i], n += sammeln.dauer[i];
  return summe > 0 ? HOEREN_HZ * n / summe : 0;
}

static void hoeren(const int16_t *b, int bilder) {
  for (int i = 0; i < bilder; i++, sammeln.bilder++) {
    const int l = b[2 * i], r = b[2 * i + 1];
    sammeln.summe[0] += l * l, sammeln.summe[1] += r * r;
    links.seit++;
    if (abs(l) <= SCHWELLE) {
      links.ruhig++;
      if (links.ruhig == PAUSE) sammeln.still += PAUSE, aussetzer++;
      else if (links.ruhig > PAUSE) sammeln.still++;
      continue;
    }
    links.ruhig = 0;
    if (l < 0) links.unten = true;
    else if (links.unten) {
      if (links.seit <= LANG) sammeln.dauer[links.seit]++, sammeln.schwingungen++;
      links.unten = false, links.seit = 0;
    }
  }
  bilder_gesamt += bilder;
  if (sammeln.bilder < FENSTER) return;
  gehoert.links = dbfs(sammeln.summe[0], sammeln.bilder), gehoert.rechts = dbfs(sammeln.summe[1], sammeln.bilder);
  gehoert.hz = hoehe(), gehoert.still = sammeln.still * 1000 / HOEREN_HZ;
  gehoert.wann = esp_timer_get_time();
  memset(&sammeln, 0, sizeof sammeln);
}

static void aufgabe(void *egal) {
  static int16_t welle[WELLE], b[2 * STUECK];
  for (int i = 0; i < WELLE; i++) welle[i] = (int16_t)(LAUT * sinf(2 * (float)M_PI * i / WELLE));
  int64_t seit = 0, fertig = 0;
  for (uint32_t wo = 0;; vTaskDelay(1)) {
    for (int n; tud_mounted() && (n = tud_audio_read(b, sizeof b)) > 0;) hoeren(b, n / 4);
    if (!nimmt_auf || !tud_mounted()) {
      seit = 0;
      continue;
    }
    // wie ein Wandler: so viele Werte, wie Zeit vergangen ist (und ein halber Puffer voraus)
    const int64_t jetzt = esp_timer_get_time();
    const uint32_t schritt = (uint32_t)(((uint64_t)ton_hz << 32) / rate());
    if (!seit) seit = jetzt - VORAUS_US, fertig = 0;
    for (int64_t soll = (jetzt - seit) * rate() / 1000000; fertig < soll;) {
      const int n = soll - fertig < STUECK ? soll - fertig : STUECK;
      for (int i = 0; i < n; i++, wo += schritt) b[i] = welle[wo >> 22];
      tud_audio_write(b, n * sizeof *b);
      fertig += n;
    }
  }
}

bool ton(const char *befehl, char *aus, size_t n) {
  if (!strncmp(befehl, "HZ ", 3)) {
    const int hz = atoi(befehl + 3);
    if (hz >= 20 && hz <= 7000) return ton_hz = hz, true;
    return snprintf(aus, n, "HZ 20 bis 7000"), false;
  }
  if (strcmp(befehl, "STAND")) return snprintf(aus, n, "unbekannt"), false;
  // ohne neue Bilder ist nichts mehr zu hören, auch wenn der Rechner den Weg offen hält
  const bool hoert = esp_timer_get_time() - gehoert.wann < 500000 + STILL_US;
  snprintf(aus, n, " spielt=%d nimmt_auf=%d links=%.1f rechts=%.1f hz=%.1f still=%d aussetzer=%lu bilder=%lu mikrofon=%d", spielt, nimmt_auf, hoert ? gehoert.links : -99,
           hoert ? gehoert.rechts : -99, hoert ? gehoert.hz : 0, hoert ? gehoert.still : 500, (unsigned long)aussetzer, (unsigned long)bilder_gesamt, ton_hz);
  return true;
}

void ton_start(void) { xTaskCreatePinnedToCore(aufgabe, "ton", 4096, NULL, 15, NULL, 0); }
