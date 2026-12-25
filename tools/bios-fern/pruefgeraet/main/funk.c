// Bluetooth-Tastatur und -Maus (HID über GATT, HOGP). Befehle, jeweils nach „BT “:
//   AN | AUS                 senden und verbinden lassen | Verbindung sauber beenden und schweigen (ausgeschaltet)
//   WEG                      ohne Abschied verstummen (leere Batterie); danach schweigt das Gerät bis „AN“
//   ART tastatur | einfach   koppeln mit Zahl, die der Rechner zeigt (tippen: PIN) | ohne Rückfrage am Gerät, wie eine Maus
//   ADRESSE fest | privat    immer dieselbe Adresse | gekoppelt alle 10 s eine andere, die nur auflösen kann, wer gekoppelt ist (RPA)
//   PIN <nnnnnn>             die gezeigte Zahl tippen
//   VERGISS                  alle Kopplungen am Gerät löschen
//   BATTERIE <0-100>         Ladestand melden
//   STAND
//   T K M C D W …            tippen und zeigen wie am USB
#include "pruefgeraet.h"
#include "esp_system.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "host/ble_hs.h"
#include "host/ble_hs_pvcy.h"
#include "host/util/util.h"
#include "nimble/nimble_port.h"
#include "nimble/nimble_port_freertos.h"
#include "services/gap/ble_svc_gap.h"
#include "services/gatt/ble_svc_gatt.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

void ble_store_config_init(void);

enum { TASTATUR, EINFACH };
enum { FEST, PRIVAT };
enum { KEINE = BLE_HS_CONN_HANDLE_NONE, AUSSEHEN_TASTATUR = 0x03C1, AUSSEHEN_MAUS = 0x03C2 };
enum { EINGANG = 1, AUSGANG = 2 };

static uint16_t verbindung = KEINE;
static bool laeuft, an, verschluesselt, gebunden, will_zahl, meldet[ID_MAUS + 1];
static uint8_t adressart, batterie = 87, leuchten, luft[6];  // luft: die eigene Adresse der letzten Verbindung
static int letzter_grund, adressen;                          // unter wie vielen Adressen nacheinander verbunden (seit VERGISS)
static uint16_t griff[ID_MAUS + 1], griff_batterie;

// ---- Dienste ----

static int geben(struct ble_gatt_access_ctxt *c, const void *d, size_t n) { return os_mbuf_append(c->om, d, n) ? BLE_ATT_ERR_INSUFFICIENT_RES : 0; }

static int batterie_lesen(uint16_t v, uint16_t a, struct ble_gatt_access_ctxt *c, void *egal) { return geben(c, &batterie, 1); }

static int beschreibung_lesen(uint16_t v, uint16_t a, struct ble_gatt_access_ctxt *c, void *egal) {
  size_t n;
  const uint8_t *d = berichte(&n);
  return geben(c, d, n);
}

static int angaben_lesen(uint16_t v, uint16_t a, struct ble_gatt_access_ctxt *c, void *egal) {
  static const uint8_t HID_111[] = {0x11, 0x01, 0x00, 0x03};  // HID 1.11, kein Land, weckt und meldet sich
  return geben(c, HID_111, sizeof HID_111);
}

static int kennung_lesen(uint16_t v, uint16_t a, struct ble_gatt_access_ctxt *c, void *egal) {
  static const uint8_t PNP[] = {0x02, 0x3A, 0x30, 0x01, 0x10, 0x00, 0x02};  // USB-Kennung 303a:1001
  return geben(c, PNP, sizeof PNP);
}

static int steuern(uint16_t v, uint16_t a, struct ble_gatt_access_ctxt *c, void *egal) { return 0; }

static int betriebsart(uint16_t v, uint16_t a, struct ble_gatt_access_ctxt *c, void *egal) {
  static const uint8_t BERICHTE = 1;
  return c->op == BLE_GATT_ACCESS_OP_READ_CHR ? geben(c, &BERICHTE, 1) : 0;
}

// Eingangsberichte sind leer, solange nichts gedrückt ist; der Ausgangsbericht sind die Leuchten
static int bericht(uint16_t v, uint16_t a, struct ble_gatt_access_ctxt *c, void *welcher) {
  static const uint8_t LEER[8];
  const int id = (intptr_t)welcher;
  if (c->op == BLE_GATT_ACCESS_OP_WRITE_CHR) return ble_hs_mbuf_to_flat(c->om, &leuchten, 1, NULL) ? BLE_ATT_ERR_UNLIKELY : 0;
  return id ? geben(c, LEER, id == ID_TASTEN ? 8 : 5) : geben(c, &leuchten, 1);
}

static int verweis(uint16_t v, uint16_t a, struct ble_gatt_access_ctxt *c, void *welcher) {
  const intptr_t id = (intptr_t)welcher;
  const uint8_t d[] = {id ? id : ID_TASTEN, id ? EINGANG : AUSGANG};
  return geben(c, d, sizeof d);
}

#define U16(n) BLE_UUID16_DECLARE(n)
#define NUR_LESEN (BLE_GATT_CHR_F_READ | BLE_GATT_CHR_F_READ_ENC)
#define VERWEIS(id) (struct ble_gatt_dsc_def[]) { {.uuid = U16(0x2908), .att_flags = BLE_ATT_F_READ | BLE_ATT_F_READ_ENC, .access_cb = verweis, .arg = (void *)(id)}, {0} }
#define EINGANGSBERICHT(id) {.uuid = U16(0x2A4D), .access_cb = bericht, .arg = (void *)(id), .val_handle = &griff[id], .descriptors = VERWEIS(id), .flags = NUR_LESEN | BLE_GATT_CHR_F_NOTIFY}

static const struct ble_gatt_svc_def DIENSTE[] = {
  {.type = BLE_GATT_SVC_TYPE_PRIMARY, .uuid = U16(0x180F), .characteristics = (struct ble_gatt_chr_def[]) {
    {.uuid = U16(0x2A19), .access_cb = batterie_lesen, .val_handle = &griff_batterie, .flags = BLE_GATT_CHR_F_READ | BLE_GATT_CHR_F_NOTIFY}, {0}}},
  {.type = BLE_GATT_SVC_TYPE_PRIMARY, .uuid = U16(0x180A), .characteristics = (struct ble_gatt_chr_def[]) {
    {.uuid = U16(0x2A50), .access_cb = kennung_lesen, .flags = BLE_GATT_CHR_F_READ}, {0}}},
  {.type = BLE_GATT_SVC_TYPE_PRIMARY, .uuid = U16(0x1812), .characteristics = (struct ble_gatt_chr_def[]) {
    {.uuid = U16(0x2A4A), .access_cb = angaben_lesen, .flags = NUR_LESEN},
    {.uuid = U16(0x2A4B), .access_cb = beschreibung_lesen, .flags = NUR_LESEN},
    {.uuid = U16(0x2A4C), .access_cb = steuern, .flags = BLE_GATT_CHR_F_WRITE_NO_RSP},
    {.uuid = U16(0x2A4E), .access_cb = betriebsart, .flags = BLE_GATT_CHR_F_READ | BLE_GATT_CHR_F_WRITE_NO_RSP},
    EINGANGSBERICHT(ID_TASTEN),
    EINGANGSBERICHT(ID_MAUS),
    {.uuid = U16(0x2A4D), .access_cb = bericht, .descriptors = VERWEIS(0),
     .flags = NUR_LESEN | BLE_GATT_CHR_F_WRITE | BLE_GATT_CHR_F_WRITE_ENC | BLE_GATT_CHR_F_WRITE_NO_RSP},
    {0}}},
  {0},
};

// ---- Verbindung ----

static void werben(void);

static int ereignis(struct ble_gap_event *e, void *egal) {
  struct ble_gap_conn_desc d;
  switch (e->type) {
  case BLE_GAP_EVENT_CONNECT:
    if (e->connect.status) return werben(), 0;
    verbindung = e->connect.conn_handle;
    if (!ble_gap_conn_find(verbindung, &d) && memcmp(luft, d.our_ota_addr.val, sizeof luft)) memcpy(luft, d.our_ota_addr.val, sizeof luft), adressen++;
    // eine Tastatur redet nur verschlüsselt: gebunden kommt der alte Schlüssel, sonst beginnt das Koppeln
    ble_gap_security_initiate(verbindung);
    return 0;
  case BLE_GAP_EVENT_DISCONNECT:
    letzter_grund = e->disconnect.reason;
    verbindung = KEINE;
    verschluesselt = gebunden = will_zahl = false;
    memset(meldet, 0, sizeof meldet);
    werben();
    return 0;
  case BLE_GAP_EVENT_ADV_COMPLETE:
    werben();
    return 0;
  case BLE_GAP_EVENT_ENC_CHANGE:
    will_zahl = false;
    letzter_grund = e->enc_change.status;
    if (!ble_gap_conn_find(e->enc_change.conn_handle, &d)) verschluesselt = d.sec_state.encrypted, gebunden = d.sec_state.bonded;
    return 0;
  case BLE_GAP_EVENT_SUBSCRIBE:
    for (int id = ID_TASTEN; id <= ID_MAUS; id++)
      if (e->subscribe.attr_handle == griff[id]) meldet[id] = e->subscribe.cur_notify;
    return 0;
  case BLE_GAP_EVENT_PASSKEY_ACTION:
    will_zahl = e->passkey.params.action == BLE_SM_IOACT_INPUT;
    return 0;
  case BLE_GAP_EVENT_REPEAT_PAIRING:
    // der Rechner hat die Kopplung vergessen und fragt neu
    if (!ble_gap_conn_find(e->repeat_pairing.conn_handle, &d)) ble_store_util_delete_peer(&d.peer_id_addr);
    return BLE_GAP_REPEAT_PAIRING_RETRY;
  }
  return 0;
}

static int kopplungen(void) {
  ble_addr_t wer[4];
  int zahl = 0;
  if (laeuft) ble_store_util_bonded_peers(wer, &zahl, sizeof wer / sizeof *wer);
  return zahl;
}

// ungekoppelt gilt eine Adresse so lange wie bei gekauften Geräten: Sie darf zwischen Fund und Klick nicht wechseln
static void wechsel_stellen(void) { ble_hs_set_rpa_timeout(kopplungen() ? 10 : 900); }

static void werben(void) {
  if (!an || verbindung != KEINE || ble_gap_adv_active()) return;
  wechsel_stellen();
  static const ble_uuid16_t HID_DIENST = BLE_UUID16_INIT(0x1812);
  const char *name = ble_svc_gap_device_name();
  struct ble_hs_adv_fields f = {
    .flags = BLE_HS_ADV_F_DISC_GEN | BLE_HS_ADV_F_BREDR_UNSUP, .uuids16 = &HID_DIENST, .num_uuids16 = 1, .uuids16_is_complete = 1,
    .appearance = ble_svc_gap_device_appearance(), .appearance_is_present = 1, .name = (const uint8_t *)name, .name_len = strlen(name), .name_is_complete = 1,
  };
  const struct ble_gap_adv_params p = {.conn_mode = BLE_GAP_CONN_MODE_UND, .disc_mode = BLE_GAP_DISC_MODE_GEN, .itvl_min = BLE_GAP_ADV_ITVL_MS(30), .itvl_max = BLE_GAP_ADV_ITVL_MS(50)};
  letzter_grund = ble_gap_adv_set_fields(&f);
  if (!letzter_grund) letzter_grund = ble_gap_adv_start(adressart, NULL, BLE_HS_FOREVER, &p, ereignis, NULL);
}

static void koppelart(int wie) {
  ble_hs_cfg.sm_io_cap = wie == EINFACH ? BLE_HS_IO_NO_INPUT_OUTPUT : BLE_HS_IO_KEYBOARD_ONLY;
  ble_hs_cfg.sm_mitm = wie != EINFACH;
  ble_svc_gap_device_appearance_set(wie == EINFACH ? AUSSEHEN_MAUS : AUSSEHEN_TASTATUR);
}

// die privaten Adressen erzeugt der Funkteil selbst
static void adresse_waehlen(void) {
  ble_hs_id_infer_auto(merke("adresse", FEST) == PRIVAT, &adressart);
  wechsel_stellen();
}

static void bereit(void) {
  ble_hs_util_ensure_addr(0);
  adresse_waehlen();
  werben();
}

static void aufgabe(void *egal) {
  nimble_port_run();
  nimble_port_freertos_deinit();
}

static bool einschalten(void) {
  if (!laeuft) {
    if (nimble_port_init() != ESP_OK) return false;
    ble_hs_cfg.sync_cb = bereit;
    ble_hs_cfg.store_status_cb = ble_store_util_status_rr;
    ble_hs_cfg.sm_bonding = 1;
    ble_hs_cfg.sm_sc = 1;
    ble_hs_cfg.sm_our_key_dist = ble_hs_cfg.sm_their_key_dist = BLE_SM_PAIR_KEY_DIST_ENC | BLE_SM_PAIR_KEY_DIST_ID;
    ble_svc_gap_init();
    ble_svc_gatt_init();
    if (ble_gatts_count_cfg(DIENSTE) || ble_gatts_add_svcs(DIENSTE)) return false;
    ble_svc_gap_device_name_set(CONFIG_BT_NIMBLE_SVC_GAP_DEVICE_NAME);
    koppelart(merke("koppelart", TASTATUR));
    ble_store_config_init();
    an = laeuft = true;
    nimble_port_freertos_init(aufgabe);
    return true;
  }
  an = true;
  if (ble_hs_synced()) werben();
  return true;
}

static void trennen(void) {
  if (verbindung != KEINE) ble_gap_terminate(verbindung, BLE_ERR_REM_USER_CONN_TERM);
  for (int i = 0; i < 200 && verbindung != KEINE; i++) vTaskDelay(pdMS_TO_TICKS(10));
}

static void ausschalten(void) {
  an = false;
  if (!laeuft) return;
  trennen();
  ble_gap_adv_stop();
}

static bool melden(uint16_t h, const void *d, size_t n) {
  for (int i = 0; i < 200 && verbindung != KEINE; i++) {
    struct os_mbuf *om = ble_hs_mbuf_from_flat(d, n);
    if (om && !ble_gatts_notify_custom(verbindung, h, om)) return true;
    vTaskDelay(pdMS_TO_TICKS(10));
  }
  return false;
}

static bool funk_senden(uint8_t id, const uint8_t *b, size_t n) {
  if (!verschluesselt || !meldet[id] || !melden(griff[id], b, n)) return false;
  vTaskDelay(pdMS_TO_TICKS(15));  // etwa ein Funkabstand: so schnell tippt eine Tastatur
  return true;
}

// ---- Befehle ----

static void stand(char *aus, size_t n) {
  const uint8_t *l = luft;
  snprintf(aus, n, " an=%d wirbt=%d verbunden=%d verschluesselt=%d gebunden=%d tasten=%d maus=%d will_zahl=%d kopplungen=%d koppelart=%s adresse=%s luft=%02X:%02X:%02X:%02X:%02X:%02X adressen=%d leuchten=%u batterie=%u grund=%d", an,
           laeuft && ble_gap_adv_active(), verbindung != KEINE, verschluesselt, gebunden, meldet[ID_TASTEN], meldet[ID_MAUS], will_zahl, kopplungen(),
           merke("koppelart", TASTATUR) == EINFACH ? "einfach" : "tastatur", merke("adresse", FEST) == PRIVAT ? "privat" : "fest", l[5], l[4], l[3], l[2], l[1], l[0], adressen, leuchten,
           batterie, letzter_grund);
}

static const char *zahl_tippen(const char *rest) {
  struct ble_sm_io io = {.action = BLE_SM_IOACT_INPUT, .passkey = strtoul(rest, NULL, 10)};
  if (!will_zahl) return "es wird keine Zahl gefragt";
  will_zahl = false;
  return ble_sm_inject_io(verbindung, &io) ? "Zahl nicht angenommen" : NULL;
}

static const char *neu_anfangen(void) {
  const bool war = an;
  ausschalten();
  if (laeuft && ble_hs_synced()) adresse_waehlen();
  return war && !einschalten() ? "Funk startet nicht" : NULL;
}

static const char *koppelart_setzen(const char *rest) {
  int wie = !strcmp(rest, "einfach") ? EINFACH : !strcmp(rest, "tastatur") ? TASTATUR : -1;
  if (wie < 0) return "ART tastatur oder einfach";
  merken("koppelart", wie);
  koppelart(wie);
  return neu_anfangen();
}

static const char *adresse_setzen(const char *rest) {
  int wie = !strcmp(rest, "privat") ? PRIVAT : !strcmp(rest, "fest") ? FEST : -1;
  if (wie < 0) return "ADRESSE fest oder privat";
  merken("adresse", wie);
  return neu_anfangen();
}

// mitten in der Verbindung neu starten: der Rechner merkt es erst an der Stille; die Antwort auf den Befehl kommt noch
static void verstummen(void *egal) {
  vTaskDelay(pdMS_TO_TICKS(200));
  esp_restart();
}

static const char *funk_befehl(const char *z, char *aus, size_t n) {
  const char *rest = z + strcspn(z, " ");
  while (*rest == ' ') rest++;
#define IST(wort) (!strncmp(z, wort, sizeof wort - 1) && (!z[sizeof wort - 1] || z[sizeof wort - 1] == ' '))
  if (IST("AN")) return merken("funk", 1), einschalten() ? NULL : "Funk startet nicht";
  if (IST("AUS")) return merken("funk", 0), ausschalten(), NULL;
  if (IST("WEG")) return merken("funk", 0), xTaskCreate(verstummen, "weg", 2048, NULL, 5, NULL), NULL;
  if (IST("STAND")) return stand(aus, n), NULL;
  if (IST("ART")) return koppelart_setzen(rest);
  if (IST("ADRESSE")) return adresse_setzen(rest);
  if (IST("PIN")) return zahl_tippen(rest);
  if (!laeuft) return "Funk ist aus";
  if (IST("VERGISS")) return trennen(), adressen = 0, memset(luft, 0, sizeof luft), ble_store_clear() ? "nicht geloescht" : NULL;
  if (IST("BATTERIE")) {
    batterie = atoi(rest) > 100 ? 100 : atoi(rest);
    return verbindung == KEINE || melden(griff_batterie, &batterie, 1) ? NULL : "nicht gemeldet";
  }
  if (z[0] && strchr("TKMCDW", z[0]) && (!z[1] || z[1] == ' ')) return eingabe(funk_senden, z[0], z[1] ? z + 2 : "") ? NULL : "ueber Funk nicht angenommen";
  return "unbekannt";
#undef IST
}

bool funk(const char *befehl, char *aus, size_t n) {
  const char *grund = funk_befehl(befehl, aus, n);
  if (grund) snprintf(aus, n, "%s", grund);
  return !grund;
}

void funk_start(void) {
  if (merke("funk", 0)) einschalten();
}
