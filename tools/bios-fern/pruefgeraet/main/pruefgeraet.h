// Prüfgerät für Ultar auf einem ESP32-S3: Tastatur, Maus, Kamera und Headset am USB, Tastatur und Maus über Bluetooth LE, WLAN.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// was am USB angemeldet ist (Befehl U)
enum { NUR_EINGABE, KAMERA_MJPEG, KAMERA_YUY2, HEADSET, ARTEN };
enum { HEADSET_STEUERUNG = 1, HEADSET_HOEREN, HEADSET_SPRECHEN };  // seine Schnittstellen hinter der Eingabe
enum { BILD_B = 640, BILD_H = 480, ROH_B = 320, ROH_H = 240 };
enum { ID_TASTEN = 1, ID_MAUS = 2 };

// Tastatur und Maus: derselbe Bericht geht an USB oder Funk
typedef bool (*sende_t)(uint8_t id, const uint8_t *bericht, size_t n);
bool eingabe(sende_t senden, char befehl, const char *rest);

void usb_start(int art);
void usb_art(int art);  // abmelden und anders wieder anmelden
int usb_jetzt(void);
bool usb_da(void);
bool usb_senden(uint8_t id, const uint8_t *bericht, size_t n);
const uint8_t *berichte(size_t *n);  // die Beschreibung beider Berichte

void kamera_start(void);
size_t bild_groesse_max(void);
uint8_t *bild_puffer(void);
const char *bild_neu(size_t n);  // NULL: gilt jetzt, sonst der Grund dagegen
void bild_testbild(void);
void kamera_stand(char *aus, size_t n);

void ton_start(void);
bool ton(const char *befehl, char *aus, size_t n);  // Befehle hinter „TON “; aus: Antwort oder Grund

void funk_start(void);
bool funk(const char *befehl, char *aus, size_t n);  // Befehle hinter „BT “; aus: Antwort oder Grund

void wlan_start(void);
bool wlan(const char *befehl, char *aus, size_t n);  // Befehle hinter „WLAN “; aus: Antwort oder Grund

uint32_t merke(const char *name, uint32_t sonst);  // Einstellungen, die einen Neustart überstehen
void merken(const char *name, uint32_t wert);
const char *merke_text(const char *name, const char *sonst, char *aus, size_t n);  // höchstens 15 Zeichen Name
void merken_text(const char *name, const char *wert);
