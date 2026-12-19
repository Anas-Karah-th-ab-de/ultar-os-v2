# Ein Bild der Kamera, die auf den Bildschirm des Zielgeraets zeigt (Standard: Logitech C920), nach kamera.jpg
param([string]$aus = "$PSScriptRoot\kamera.jpg", [string]$kamera = "HD Pro Webcam C920")
ffmpeg -hide_banner -loglevel error -y -f dshow -video_size 1920x1080 -i video="$kamera" -vf "select=gte(n\,8)" -frames:v 1 -update 1 $aus
(Get-Item $aus).Length
