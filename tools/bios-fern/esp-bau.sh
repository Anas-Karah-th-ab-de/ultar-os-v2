# Baut und spielt hidbridge.ino auf einen ESP32-S3 (Arduino-CLI, Board esp32s3; USB-Anschluss /dev/ttyACM0).
# Aufruf im Ordner, der hidbridge.ino enthaelt.
set -e; cd "$(dirname "$0")"
command -v arduino-cli >/dev/null || { curl -fsSL https://raw.githubusercontent.com/arduino/arduino-cli/master/install.sh | BINDIR=/usr/local/bin sh >/dev/null; }
arduino-cli config init --overwrite >/dev/null 2>&1 || true
arduino-cli config add board_manager.additional_urls https://espressif.github.io/arduino-esp32/package_esp32_index.json
arduino-cli core update-index >/dev/null && arduino-cli core install esp32:esp32 2>&1 | tail -1
b=$(mktemp -d)/hidbridge; mkdir -p "$b" && cp hidbridge.ino "$b"/
arduino-cli compile -b esp32:esp32:esp32s3:USBMode=default,CDCOnBoot=default "$b" 2>&1 | tail -3
arduino-cli upload -b esp32:esp32:esp32s3:USBMode=default,CDCOnBoot=default -p "${ESP_TTY:-/dev/ttyACM0}" "$b" 2>&1 | tail -3
