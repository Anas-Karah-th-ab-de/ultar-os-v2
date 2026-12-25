// Das Mikrofon der Kamera (USB Audio 1.0, 16 kHz, 16 bit, ein Kanal): solange jemand aufnimmt, ein Dauerton von 440 Hz.
// Daran sieht man in der Aufnahme, dass der Ton wirklich von diesem Gerät kommt.
#include "pruefgeraet.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "tusb.h"
#include <math.h>

enum { RATE = 16000, TON_HZ = 440, LAUT = 8000, STUECK = RATE / 40, VORAUS_US = 8000 };  // 25 ms sind 11 ganze Wellen

static volatile bool laeuft;

bool tud_audio_set_itf_cb(uint8_t anschluss, tusb_control_request_t const *r) {
  laeuft = tu_u16_low(r->wValue) != 0;
  return true;
}

bool tud_audio_set_itf_close_ep_cb(uint8_t anschluss, tusb_control_request_t const *r) {
  laeuft = false;
  return true;
}

static void aufgabe(void *egal) {
  static int16_t welle[STUECK];
  for (int i = 0; i < STUECK; i++) welle[i] = (int16_t)(LAUT * sinf(2 * (float)M_PI * TON_HZ * i / RATE));
  int64_t seit = 0, fertig = 0;
  for (;; vTaskDelay(1)) {
    if (!laeuft || !tud_mounted()) {
      seit = 0;
      continue;
    }
    // wie ein Wandler: so viele Werte, wie Zeit vergangen ist (und ein halber Puffer voraus)
    const int64_t jetzt = esp_timer_get_time();
    if (!seit) seit = jetzt - VORAUS_US, fertig = 0;
    for (int64_t soll = (jetzt - seit) * RATE / 1000000; fertig < soll;) {
      const int an = fertig % STUECK, n = soll - fertig < STUECK - an ? soll - fertig : STUECK - an;
      tud_audio_write(welle + an, n * sizeof *welle);
      fertig += n;
    }
  }
}

void ton_start(void) { xTaskCreatePinnedToCore(aufgabe, "ton", 3072, NULL, 15, NULL, 0); }
