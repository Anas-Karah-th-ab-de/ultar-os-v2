// USB-Seite: Anmeldung als Tastatur und Maus (Art 0, wie die frühere Brücke), dazu eine Kamera mit Mikrofon, mit MJPEG (Art 1)
// oder nur mit unkomprimierten Bildern (Art 2), oder ein Headset (Art 3). Kennung und Name bleiben, damit das Prüfgerät immer gleich zu finden ist. Die Eingabe
// meldet sich als Starttastatur: das Firmware-Menü nimmt nur solche und bekommt dann Berichte ohne Kennzahl, also ohne Maus.
#include "pruefgeraet.h"
#include "esp_private/usb_phy.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"
#include "freertos/task.h"
#include "tusb.h"
#include <string.h>

enum { EP_LEUCHTEN = 0x01, EP_HOEREN = 0x02, EP_EINGABE = 0x81, EP_KAMERA = 0x82, EP_TON = 0x83, PAKET = 512, TONPAKET = 34 };
enum { SCHN_EINGABE, SCHN_STEUERUNG, SCHN_BILDER, SCHN_TON, SCHN_TONSTROM, SCHNITTSTELLEN };
enum { KLEMME_LINSE = 1, KLEMME_USB = 2, KLEMME_MIKROFON = 1 };
enum { HS_SPIELT = 1, HS_OHR, HS_MUND, HS_NIMMT_AUF, KLEMME_HEADSET = 0x0402 };
enum { TEXT_SPRACHE, TEXT_HERSTELLER, TEXT_NAME, TEXT_NUMMER, TEXT_KAMERA, TEXT_HEADSET };

static int art;
static SemaphoreHandle_t eingabe_riegel;

static const uint8_t BERICHTE[] = {
  TUD_HID_REPORT_DESC_KEYBOARD(HID_REPORT_ID(ID_TASTEN)),
  TUD_HID_REPORT_DESC_MOUSE(HID_REPORT_ID(ID_MAUS)),
};

static const tusb_desc_device_t GERAET = {
  .bLength = sizeof(tusb_desc_device_t), .bDescriptorType = TUSB_DESC_DEVICE, .bcdUSB = 0x0200,
  .bDeviceClass = TUSB_CLASS_MISC, .bDeviceSubClass = MISC_SUBCLASS_COMMON, .bDeviceProtocol = MISC_PROTOCOL_IAD,
  .bMaxPacketSize0 = CFG_TUD_ENDPOINT0_SIZE, .idVendor = 0x303A, .idProduct = 0x1001, .bcdDevice = 0x0200,
  .iManufacturer = TEXT_HERSTELLER, .iProduct = TEXT_NAME, .iSerialNumber = TEXT_NUMMER, .bNumConfigurations = 1,
};

#define FOLGE(fps) (10000000 / (fps))
#define EINGABE_TEIL TUD_HID_INOUT_DESCRIPTOR(SCHN_EINGABE, 0, HID_ITF_PROTOCOL_KEYBOARD, sizeof BERICHTE, EP_LEUCHTEN, EP_EINGABE, CFG_TUD_HID_EP_BUFSIZE, 1)
// Kamera nach UVC 1.5: Steuerung mit Linse und USB-Klemme, dann die Bilder; ohne Bildstrom (0) und mit (1)
#define KAMERA_KOPF \
  TUD_VIDEO_DESC_IAD(SCHN_STEUERUNG, 2, TEXT_KAMERA), \
  TUD_VIDEO_DESC_STD_VC(SCHN_STEUERUNG, 0, TEXT_KAMERA), \
  TUD_VIDEO_DESC_CS_VC(0x0150, TUD_VIDEO_DESC_CAMERA_TERM_LEN + TUD_VIDEO_DESC_OUTPUT_TERM_LEN, 27000000, SCHN_BILDER), \
  TUD_VIDEO_DESC_CAMERA_TERM(KLEMME_LINSE, 0, 0, 0, 0, 0, 0), \
  TUD_VIDEO_DESC_OUTPUT_TERM(KLEMME_USB, VIDEO_TT_STREAMING, 0, KLEMME_LINSE, 0), \
  TUD_VIDEO_DESC_STD_VS(SCHN_BILDER, 0, 0, TEXT_KAMERA)
#define KAMERA_STROM \
  TUD_VIDEO_DESC_CS_VS_COLOR_MATCHING(VIDEO_COLOR_PRIMARIES_BT709, VIDEO_COLOR_XFER_CH_BT709, VIDEO_COLOR_COEF_SMPTE170M), \
  TUD_VIDEO_DESC_STD_VS(SCHN_BILDER, 1, 1, TEXT_KAMERA), \
  TUD_VIDEO_DESC_EP_ISO(EP_KAMERA, PAKET, 1)
// Mikrofon nach USB Audio 1.0: ein Kanal, 16 bit, 16 kHz (ton.c), ohne Regler
#define TON_TEIL \
  TUD_AUDIO10_DESC_STD_AC(SCHN_TON, 0, TEXT_KAMERA), \
  TUD_AUDIO10_DESC_CS_AC(0x0100, TUD_AUDIO10_DESC_INPUT_TERM_LEN + TUD_AUDIO10_DESC_OUTPUT_TERM_LEN, SCHN_TONSTROM), \
  TUD_AUDIO10_DESC_INPUT_TERM(KLEMME_MIKROFON, AUDIO_TERM_TYPE_IN_GENERIC_MIC, 0, 1, AUDIO10_CHANNEL_CONFIG_NON_PREDEFINED, 0, 0), \
  TUD_AUDIO10_DESC_OUTPUT_TERM(KLEMME_USB, AUDIO_TERM_TYPE_USB_STREAMING, 0, KLEMME_MIKROFON, 0), \
  TUD_AUDIO10_DESC_STD_AS_INT(SCHN_TONSTROM, 0, 0, 0), \
  TUD_AUDIO10_DESC_STD_AS_INT(SCHN_TONSTROM, 1, 1, 0), \
  TUD_AUDIO10_DESC_CS_AS_INT(KLEMME_USB, 1, AUDIO10_DATA_FORMAT_TYPE_I_PCM), \
  TUD_AUDIO10_DESC_TYPE_I_FORMAT(1, 2, 16, 16000), \
  TUD_AUDIO10_DESC_STD_AS_ISO_EP(EP_TON, (uint8_t)TUSB_XFER_ISOCHRONOUS | (uint8_t)TUSB_ISO_EP_ATT_ASYNCHRONOUS, TONPAKET, 1, 0), \
  TUD_AUDIO10_DESC_CS_AS_ISO_EP(0, 0, 0)
// Headset nach USB Audio 1.0: Kopfhörer mit zwei Kanälen und Mikrofon mit einem, 16 bit, 48 kHz, ohne Regler
#define TONSTROM(schnittstelle, klemme, kanaele, ep, takt, paket) \
  TUD_AUDIO10_DESC_STD_AS_INT(schnittstelle, 0, 0, 0), \
  TUD_AUDIO10_DESC_STD_AS_INT(schnittstelle, 1, 1, 0), \
  TUD_AUDIO10_DESC_CS_AS_INT(klemme, 1, AUDIO10_DATA_FORMAT_TYPE_I_PCM), \
  TUD_AUDIO10_DESC_TYPE_I_FORMAT(kanaele, 2, 16, 48000), \
  TUD_AUDIO10_DESC_STD_AS_ISO_EP(ep, (uint8_t)TUSB_XFER_ISOCHRONOUS | (uint8_t)(takt), paket, 1, 0), \
  TUD_AUDIO10_DESC_CS_AS_ISO_EP(0, 0, 0)
#define HEADSET_TEIL \
  TUD_AUDIO10_DESC_STD_AC(HEADSET_STEUERUNG, 0, TEXT_HEADSET), \
  TUD_AUDIO10_DESC_CS_AC(0x0100, 2 * (TUD_AUDIO10_DESC_INPUT_TERM_LEN + TUD_AUDIO10_DESC_OUTPUT_TERM_LEN), HEADSET_HOEREN, HEADSET_SPRECHEN), \
  TUD_AUDIO10_DESC_INPUT_TERM(HS_SPIELT, AUDIO_TERM_TYPE_USB_STREAMING, 0, 2, AUDIO10_CHANNEL_CONFIG_LEFT_FRONT | AUDIO10_CHANNEL_CONFIG_RIGHT_FRONT, 0, 0), \
  TUD_AUDIO10_DESC_OUTPUT_TERM(HS_OHR, KLEMME_HEADSET, HS_MUND, HS_SPIELT, 0), \
  TUD_AUDIO10_DESC_INPUT_TERM(HS_MUND, KLEMME_HEADSET, HS_OHR, 1, AUDIO10_CHANNEL_CONFIG_NON_PREDEFINED, 0, 0), \
  TUD_AUDIO10_DESC_OUTPUT_TERM(HS_NIMMT_AUF, AUDIO_TERM_TYPE_USB_STREAMING, 0, HS_MUND, 0), \
  TONSTROM(HEADSET_HOEREN, HS_SPIELT, 2, EP_HOEREN, TUSB_ISO_EP_ATT_ADAPTIVE, CFG_TUD_AUDIO_FUNC_1_EP_OUT_SZ_MAX), \
  TONSTROM(HEADSET_SPRECHEN, HS_NIMMT_AUF, 1, EP_TON, TUSB_ISO_EP_ATT_ASYNCHRONOUS, CFG_TUD_AUDIO_FUNC_1_EP_IN_SZ_MAX)
#define FORMAT_LAENGE(format, bild) ((format) + (bild) + TUD_VIDEO_DESC_CS_VS_COLOR_MATCHING_LEN)

static const uint8_t NUR_EINGABE_TEILE[] = {EINGABE_TEIL};
static const uint8_t HEADSET_TEILE[] = {EINGABE_TEIL, HEADSET_TEIL};

enum { JPEG_MAX = 256 * 1024, JPEG_FPS = 10, ROH_FPS = 3, ROH_LAENGE = ROH_B * ROH_H * 2 };

static const uint8_t MJPEG_TEILE[] = {
  EINGABE_TEIL, KAMERA_KOPF,
  TUD_VIDEO_DESC_CS_VS_INPUT(1, FORMAT_LAENGE(TUD_VIDEO_DESC_CS_VS_FMT_MJPEG_LEN, TUD_VIDEO_DESC_CS_VS_FRM_MJPEG_CONT_LEN), EP_KAMERA, 0, KLEMME_USB, 0, 0, 0, 0),
  TUD_VIDEO_DESC_CS_VS_FMT_MJPEG(1, 1, 0, 1, 0, 0, 0, 0),
  TUD_VIDEO_DESC_CS_VS_FRM_MJPEG_CONT(1, 0, BILD_B, BILD_H, JPEG_MAX * 8, JPEG_MAX * 8 * JPEG_FPS, JPEG_MAX, FOLGE(JPEG_FPS), FOLGE(JPEG_FPS), FOLGE(1), FOLGE(JPEG_FPS)),
  KAMERA_STROM, TON_TEIL,
};
static const uint8_t YUY2_TEILE[] = {
  EINGABE_TEIL, KAMERA_KOPF,
  TUD_VIDEO_DESC_CS_VS_INPUT(1, FORMAT_LAENGE(TUD_VIDEO_DESC_CS_VS_FMT_UNCOMPR_LEN, TUD_VIDEO_DESC_CS_VS_FRM_UNCOMPR_CONT_LEN), EP_KAMERA, 0, KLEMME_USB, 0, 0, 0, 0),
  TUD_VIDEO_DESC_CS_VS_FMT_UNCOMPR(1, 1, TUD_VIDEO_GUID_YUY2, 16, 1, 0, 0, 0, 0),
  TUD_VIDEO_DESC_CS_VS_FRM_UNCOMPR_CONT(1, 0, ROH_B, ROH_H, ROH_LAENGE * 8, ROH_LAENGE * 8 * ROH_FPS, ROH_LAENGE, FOLGE(ROH_FPS), FOLGE(ROH_FPS), FOLGE(1), FOLGE(ROH_FPS)),
  KAMERA_STROM, TON_TEIL,
};
static const struct { const uint8_t *teile; uint16_t laenge; uint8_t schnittstellen; } ANMELDUNG[ARTEN] = {
  {NUR_EINGABE_TEILE, sizeof NUR_EINGABE_TEILE, 1},
  {MJPEG_TEILE, sizeof MJPEG_TEILE, SCHNITTSTELLEN},
  {YUY2_TEILE, sizeof YUY2_TEILE, SCHNITTSTELLEN},
  {HEADSET_TEILE, sizeof HEADSET_TEILE, HEADSET_SPRECHEN + 1},
};

uint8_t const *tud_descriptor_device_cb(void) { return (uint8_t const *)&GERAET; }

uint8_t const *tud_descriptor_configuration_cb(uint8_t nr) {
  static uint8_t ganz[TUD_CONFIG_DESC_LEN + sizeof MJPEG_TEILE + sizeof YUY2_TEILE];
  uint16_t n = TUD_CONFIG_DESC_LEN + ANMELDUNG[art].laenge;
  const uint8_t kopf[] = {TUD_CONFIG_DESCRIPTOR(1, ANMELDUNG[art].schnittstellen, 0, n, TUSB_DESC_CONFIG_ATT_SELF_POWERED | TUSB_DESC_CONFIG_ATT_REMOTE_WAKEUP, 500)};
  memcpy(ganz, kopf, sizeof kopf);
  memcpy(ganz + sizeof kopf, ANMELDUNG[art].teile, ANMELDUNG[art].laenge);
  return ganz;
}

uint16_t const *tud_descriptor_string_cb(uint8_t nr, uint16_t sprache) {
  static const char *TEXTE[] = {[TEXT_HERSTELLER] = "Espressif Systems", [TEXT_NAME] = "Ultar-Pruef-HID", [TEXT_NUMMER] = "ultar-pruefgeraet", [TEXT_KAMERA] = "Ultar-Pruefkamera", [TEXT_HEADSET] = "Ultar-Pruefheadset"};
  static uint16_t aus[33];
  size_t n = 1;
  if (nr == TEXT_SPRACHE) {
    aus[1] = 0x0409;
  } else {
    if (nr >= sizeof TEXTE / sizeof *TEXTE) return NULL;
    for (n = 0; TEXTE[nr][n] && n < 32; n++) aus[1 + n] = (uint8_t)TEXTE[nr][n];
  }
  aus[0] = (uint16_t)(TUSB_DESC_STRING << 8 | (2 * n + 2));
  return aus;
}

const uint8_t *berichte(size_t *n) {
  *n = sizeof BERICHTE;
  return BERICHTE;
}

uint8_t const *tud_hid_descriptor_report_cb(uint8_t schnittstelle) { return BERICHTE; }
uint16_t tud_hid_get_report_cb(uint8_t s, uint8_t id, hid_report_type_t t, uint8_t *puffer, uint16_t n) { return 0; }
void tud_hid_set_report_cb(uint8_t s, uint8_t id, hid_report_type_t t, uint8_t const *puffer, uint16_t n) {}

int usb_jetzt(void) { return art; }
bool usb_da(void) { return tud_mounted(); }

void usb_art(int neu) {
  tud_disconnect();
  // länger als 2 s weg: QEMU sieht nur alle 2 s nach und gibt ein Gerät nach drei Fehlversuchen auf, solange es nicht einmal fehlte
  vTaskDelay(pdMS_TO_TICKS(2500));
  art = neu;
  tud_connect();
}

bool usb_senden(uint8_t id, const uint8_t *bericht, size_t n) {
  bool ok = false;
  if (tud_hid_get_protocol() == HID_PROTOCOL_BOOT) {
    if (id != ID_TASTEN) return false;
    id = 0;
  }
  xSemaphoreTake(eingabe_riegel, portMAX_DELAY);
  if (tud_suspended()) tud_remote_wakeup();
  for (int i = 0; i < 500 && !ok; i++) {
    ok = tud_hid_ready() && tud_hid_report(id, bericht, n);
    if (!ok) vTaskDelay(1);
  }
  // erst weiter, wenn der Rechner den Bericht geholt hat: sonst überholt ihn der nächste Befehl
  for (int i = 0; ok && i < 100 && !tud_hid_ready(); i++) vTaskDelay(1);
  xSemaphoreGive(eingabe_riegel);
  return ok;
}

static void aufgabe(void *egal) {
  for (;;) tud_task();
}

void usb_start(int gewaehlt) {
  static usb_phy_handle_t leitung;
  const usb_phy_config_t c = {.controller = USB_PHY_CTRL_OTG, .target = USB_PHY_TARGET_INT, .otg_mode = USB_OTG_MODE_DEVICE};
  art = gewaehlt;
  eingabe_riegel = xSemaphoreCreateMutex();
  ESP_ERROR_CHECK(usb_new_phy(&c, &leitung));
  const tusb_rhport_init_t r = {.role = TUSB_ROLE_DEVICE, .speed = TUSB_SPEED_FULL};
  tusb_init(0, &r);
  xTaskCreatePinnedToCore(aufgabe, "usb", 4096, NULL, 20, NULL, 1);
}
