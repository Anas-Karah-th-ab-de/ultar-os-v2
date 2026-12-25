// Das Mikrofon der Kamera (USB Audio 1.0, 16 kHz, 16 bit, ein Kanal): solange jemand aufnimmt, ein Dauerton von 440 Hz.
// Daran sieht man in der Aufnahme, dass der Ton wirklich von diesem Gerät kommt.
#include "pruefgeraet.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "tusb.h"
#include <math.h>

enum { RATE = 16000, TON_HZ = 440, LAUT = 8000, STUECK = RATE / 40 };  // 25 ms sind 11 ganze Wellen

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
  for (size_t an = 0;; vTaskDelay(1)) {
    if (!laeuft || !tud_mounted()) continue;
    // so viel, wie hineinpasst; der Rest kommt beim nächsten Mal
    size_t n = tud_audio_write((uint8_t *)welle + an, sizeof welle - an);
    an = (an + n) % sizeof welle;
  }
}

void ton_start(void) { xTaskCreatePinnedToCore(aufgabe, "ton", 3072, NULL, 15, NULL, 0); }
