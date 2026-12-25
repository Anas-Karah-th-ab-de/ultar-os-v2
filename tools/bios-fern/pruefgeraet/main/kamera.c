// Die Kamera: ein Bild aus dem Speicher (Testbild oder über die Leitung geschickt), darin unten eine laufende Nummer.
// MJPEG: das Bild besteht aus Stücken von 80x16 Pixeln, die jedes für sich lesbar sind (Neustartmarken, bild.py); in die
// unteren zwei Reihen kommen fertige Ziffernstücke. Unkomprimiert: das Bild wird einmal ausgepackt, die Nummer gemalt.
#include "pruefgeraet.h"
#include "esp32s3/rom/tjpgd.h"
#include "esp_heap_caps.h"
#include "esp_partition.h"
#include "esp_rom_crc.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"
#include "freertos/task.h"
#include "tusb.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { GROESSTES = 200 * 1024, STUECKE_MAX = 1200, STELLEN = 8 };

extern const uint8_t testbild_an[] asm("_binary_testbild_jpg_start"), testbild_ab[] asm("_binary_testbild_jpg_end");
extern const uint8_t ziffern[] asm("_binary_ziffern_bin_start");

typedef struct { uint32_t ort; uint16_t laenge; } stueck_t;
typedef struct { uint8_t art[4]; uint32_t tabellen; uint16_t spalten; uint8_t reihen, zahl; struct { uint16_t ort, laenge; } teil[]; } ziffern_t;
typedef struct { uint32_t art, laenge, pruefsumme; } ablage_t;
static const uint32_t ABLAGE = 0x444c4942;

static uint8_t *neu, *bild, *rahmen, *roh[2];
static size_t bild_laenge, kopf_laenge, stuecke;
static bool mit_nummer, eigenes;
static stueck_t *stueck;
static uint32_t nummer, gesendet, misslungen;
static SemaphoreHandle_t riegel, fertig;

// ---- JPEG zerlegen ----

static uint32_t fnv(uint32_t s, const uint8_t *p, size_t n) {
  while (n--) s = (s ^ *p++) * 0x01000193u;
  return s;
}

// Kopf und Stücke des Bilds; NULL oder der Grund, warum es keins ist
static const char *zerlegen(void) {
  const uint8_t *d = bild;
  size_t i = 2, n = bild_laenge;
  uint32_t tabellen = 0x811C9DC5u;
  uint16_t b = 0, h = 0;
  if (n < 100 || d[0] != 0xFF || d[1] != 0xD8 || d[n - 2] != 0xFF || d[n - 1] != 0xD9) return "kein ganzes JPEG";
  for (;;) {
    if (i + 4 > n || d[i] != 0xFF) return "Kopf kaputt";
    uint8_t a = d[i + 1];
    size_t l = d[i + 2] << 8 | d[i + 3];
    if (l < 2 || i + 2 + l > n) return "Kopf kaputt";
    if (a == 0xC0) h = d[i + 5] << 8 | d[i + 6], b = d[i + 7] << 8 | d[i + 8];
    if (a == 0xC2) return "fortschreitendes JPEG";
    if (a == 0xDB || a == 0xC4 || a == 0xDD || a == 0xC0 || a == 0xDA) tabellen = fnv(tabellen, d + i + 1, l + 1);
    i += 2 + l;
    if (a == 0xDA) break;
  }
  if (b != BILD_B || h != BILD_H) return "nicht 640x480";
  kopf_laenge = i;
  stuecke = 0;
  for (size_t an = i; i + 1 < n; i++) {
    if (d[i] != 0xFF || d[i + 1] == 0) continue;
    if (stuecke == STUECKE_MAX) return "zu viele Stücke";
    stueck[stuecke++] = (stueck_t){an, i - an};
    if (d[i + 1] == 0xD9) break;
    an = ++i + 1;
  }
  const ziffern_t *z = (const ziffern_t *)ziffern;
  mit_nummer = tabellen == z->tabellen && stuecke > (size_t)z->spalten * z->reihen;
  return NULL;
}

// Das Bild mit der Nummer nr im Rahmen; seine Länge
static size_t jpeg_rahmen(uint32_t nr) {
  const ziffern_t *z = (const ziffern_t *)ziffern;
  const uint8_t *stoff = (const uint8_t *)&z->teil[z->zahl * z->reihen];
  size_t ab = mit_nummer ? stuecke - z->spalten * z->reihen : stuecke, n = kopf_laenge;
  char text[STELLEN + 1];
  snprintf(text, sizeof text, "%0*lu", STELLEN, (unsigned long)(nr % 100000000u));
  memcpy(rahmen, bild, kopf_laenge);
  for (size_t i = 0; i < stuecke; i++) {
    const uint8_t *q = bild + stueck[i].ort;
    size_t l = stueck[i].laenge;
    if (i >= ab) {
      size_t k = (text[(i - ab) % z->spalten] - '0') * z->reihen + (i - ab) / z->spalten;
      q = stoff + z->teil[k].ort;
      l = z->teil[k].laenge;
    }
    memcpy(rahmen + n, q, l);
    n += l;
    if (i + 1 < stuecke) rahmen[n++] = 0xFF, rahmen[n++] = 0xD0 + i % 8;
  }
  rahmen[n++] = 0xFF, rahmen[n++] = 0xD9;
  return n;
}

// ---- unkomprimiert ----

static size_t gelesen;

static UINT liefern(JDEC *j, BYTE *nach, UINT n) {
  if (gelesen + n > bild_laenge) n = bild_laenge - gelesen;
  if (nach) memcpy(nach, bild + gelesen, n);
  gelesen += n;
  return n;
}

static uint8_t *malen_in;

// ein ausgepacktes Rechteck (RGB, schon auf 320x240 verkleinert) als YUY2 ablegen
static UINT ablegen(JDEC *j, void *rgb, JRECT *r) {
  const uint8_t *q = rgb;
  for (int y = r->top; y <= r->bottom; y++)
    for (int x = r->left; x <= r->right; x++, q += 3) {
      if (x >= ROH_B || y >= ROH_H) continue;
      uint8_t *p = malen_in + (y * ROH_B + x) * 2;
      p[0] = ((66 * q[0] + 129 * q[1] + 25 * q[2] + 128) >> 8) + 16;
      p[1] = x & 1 ? ((112 * q[0] - 94 * q[1] - 18 * q[2] + 128) >> 8) + 128 : ((-38 * q[0] - 74 * q[1] + 112 * q[2] + 128) >> 8) + 128;
    }
  return 1;
}

static const char *auspacken(void) {
  static uint8_t arbeit[4096];
  JDEC j;
  malen_in = roh[0];
  gelesen = 0;
  if (jd_prepare(&j, liefern, arbeit, sizeof arbeit, NULL) != JDR_OK || jd_decomp(&j, ablegen, 1) != JDR_OK) return "JPEG nicht lesbar";
  memcpy(roh[1], roh[0], ROH_B * ROH_H * 2);
  return NULL;
}

static const uint8_t PUNKTE[10][7] = {
  {14, 17, 19, 21, 25, 17, 14}, {4, 12, 4, 4, 4, 4, 14}, {14, 17, 1, 2, 4, 8, 31}, {31, 2, 4, 2, 1, 17, 14}, {2, 6, 10, 18, 31, 2, 2},
  {31, 16, 30, 1, 1, 17, 14}, {6, 8, 16, 30, 17, 17, 14}, {31, 1, 2, 4, 8, 8, 8}, {14, 17, 17, 14, 17, 17, 14}, {14, 17, 17, 15, 1, 2, 12},
};

// die Nummer weiß auf schwarz in die unteren 16 Zeilen, jeder Punkt 2x2
static void nummer_malen(uint8_t *p, uint32_t nr) {
  char text[STELLEN + 1];
  snprintf(text, sizeof text, "%0*lu", STELLEN, (unsigned long)(nr % 100000000u));
  for (int i = (ROH_H - 16) * ROH_B; i < ROH_H * ROH_B; i++) p[2 * i] = 16, p[2 * i + 1] = 128;
  for (int s = 0; s < STELLEN; s++)
    for (int y = 0; y < 14; y++)
      for (int x = 0; x < 10; x++)
        if (PUNKTE[text[s] - '0'][y / 2] >> (4 - x / 2) & 1) p[2 * ((ROH_H - 15 + y) * ROH_B + s * 40 + 15 + x)] = 235;
}

// ---- Strom ----

void tud_video_frame_xfer_complete_cb(uint_fast8_t steuerung, uint_fast8_t strom) { xSemaphoreGive(fertig); }

static void aufgabe(void *egal) {
  int64_t naechstes = 0;
  int puffer = 0;
  for (;;) {
    if (!tud_video_n_streaming(0, 0)) {
      vTaskDelay(pdMS_TO_TICKS(5));
      naechstes = 0;
      continue;
    }
    const bool unkomprimiert = usb_jetzt() == KAMERA_YUY2;
    const int64_t folge = unkomprimiert ? 333333 : 100000;
    int64_t jetzt = esp_timer_get_time();
    if (jetzt < naechstes) vTaskDelay(pdMS_TO_TICKS((naechstes - jetzt + 999) / 1000));
    naechstes = (naechstes && jetzt - naechstes < folge ? naechstes : jetzt) + folge;
    xSemaphoreTake(riegel, portMAX_DELAY);
    uint8_t *was = rahmen;
    size_t n = ROH_B * ROH_H * 2;
    if (unkomprimiert) nummer_malen(was = roh[puffer ^= 1], nummer);
    else n = jpeg_rahmen(nummer);
    xSemaphoreGive(riegel);
    nummer++;
    xSemaphoreTake(fertig, 0);
    // ein abgebrochener Strom meldet kein Ende
    if (tud_video_n_frame_xfer(0, 0, was, n) && xSemaphoreTake(fertig, pdMS_TO_TICKS(2000))) gesendet++;
    else misslungen++, vTaskDelay(pdMS_TO_TICKS(5));
  }
}

// ---- Bild wechseln ----

size_t bild_groesse_max(void) { return GROESSTES; }
uint8_t *bild_puffer(void) { return neu; }

static const char *gelten(const uint8_t *d, size_t n) {
  memcpy(bild, d, n);
  bild_laenge = n;
  const char *grund = zerlegen();
  return grund ? grund : auspacken();
}

static const esp_partition_t *platz(void) { return esp_partition_find_first(ESP_PARTITION_TYPE_DATA, 0x40, "bild"); }

void bild_testbild(void) {
  const esp_partition_t *p = platz();
  xSemaphoreTake(riegel, portMAX_DELAY);
  gelten(testbild_an, testbild_ab - testbild_an);
  eigenes = false;
  xSemaphoreGive(riegel);
  if (p) esp_partition_erase_range(p, 0, p->erase_size);
}

const char *bild_neu(size_t n) {
  xSemaphoreTake(riegel, portMAX_DELAY);
  const char *grund = gelten(neu, n);
  eigenes = !grund;
  if (grund) gelten(testbild_an, testbild_ab - testbild_an);
  xSemaphoreGive(riegel);
  const esp_partition_t *p = platz();
  if (grund || !p) return grund;
  // es bleibt über das Umschalten (Neustart) hinweg
  const ablage_t a = {ABLAGE, n, esp_rom_crc32_le(0, neu, n)};
  size_t ganz = (sizeof a + n + p->erase_size - 1) / p->erase_size * p->erase_size;
  if (esp_partition_erase_range(p, 0, ganz) || esp_partition_write(p, sizeof a, neu, n) || esp_partition_write(p, 0, &a, sizeof a)) return "gilt, aber nicht abgelegt";
  return NULL;
}

void kamera_stand(char *aus, size_t n) {
  snprintf(aus, n, "bild=%s nummer=%s laeuft=%d gesendet=%lu misslungen=%lu", eigenes ? "eigenes" : "testbild", mit_nummer ? "ja" : "nein",
           tud_video_n_streaming(0, 0), (unsigned long)gesendet, (unsigned long)misslungen);
}

void kamera_start(void) {
  riegel = xSemaphoreCreateMutex();
  fertig = xSemaphoreCreateBinary();
  neu = heap_caps_malloc(GROESSTES, MALLOC_CAP_SPIRAM);
  bild = heap_caps_malloc(GROESSTES, MALLOC_CAP_SPIRAM);
  rahmen = heap_caps_malloc(GROESSTES + 16 * 1024, MALLOC_CAP_SPIRAM);
  roh[0] = heap_caps_malloc(ROH_B * ROH_H * 2, MALLOC_CAP_SPIRAM);
  roh[1] = heap_caps_malloc(ROH_B * ROH_H * 2, MALLOC_CAP_SPIRAM);
  stueck = heap_caps_malloc(STUECKE_MAX * sizeof *stueck, MALLOC_CAP_SPIRAM);
  if (!neu || !bild || !rahmen || !roh[0] || !roh[1] || !stueck) abort();
  const esp_partition_t *p = platz();
  ablage_t a = {0};
  if (p) esp_partition_read(p, 0, &a, sizeof a);
  eigenes = a.art == ABLAGE && a.laenge <= GROESSTES && !esp_partition_read(p, sizeof a, neu, a.laenge) && esp_rom_crc32_le(0, neu, a.laenge) == a.pruefsumme && !gelten(neu, a.laenge);
  if (!eigenes) gelten(testbild_an, testbild_ab - testbild_an);
  xTaskCreatePinnedToCore(aufgabe, "kamera", 4096, NULL, 10, NULL, 0);
}
