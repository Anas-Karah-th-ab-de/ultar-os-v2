# Prüfgerät (ESP32-S3) an COM15 (sonst ESP_PORT): sendet Befehlszeilen und zeigt die Antworten, z. B.  .\esp.ps1 "K down*3" "K enter"
# Befehle: tools/bios-fern/pruefgeraet/main/main.c und funk.c; "K down*3" = dreimal. Ein Bild vor die Linse: "J C:\…\bild.jpg"
param([Parameter(Position=0, ValueFromRemainingArguments=$true)][string[]]$cmds)
$pause = 350; if ($env:ESP_PAUSE) { $pause = [int]$env:ESP_PAUSE }
$port = "COM15"; if ($env:ESP_PORT) { $port = $env:ESP_PORT }
function Crc32([byte[]]$d) {
  $t = foreach ($i in 0..255) { [long]$c = $i; foreach ($k in 1..8) { $c = if ($c -band 1) { 0xEDB88320L -bxor ($c -shr 1) } else { $c -shr 1 } }; $c }
  [long]$c = 0xFFFFFFFFL; foreach ($b in $d) { $c = $t[($c -bxor $b) -band 255] -bxor ($c -shr 8) }
  '{0:x8}' -f ($c -bxor 0xFFFFFFFFL)
}
function Senden([string]$z) {
  if ($z -match '^J (.*\D.*)$') {
    $d = [IO.File]::ReadAllBytes($Matches[1]); $b = [Convert]::ToBase64String($d); $p.WriteLine("J $($d.Length) $(Crc32 $d)")
    for ($i = 0; $i -lt $b.Length; $i += 1024) { $p.WriteLine($b.Substring($i, [Math]::Min(1024, $b.Length - $i))) }
  } else { $p.WriteLine($z) }
}
$p = New-Object System.IO.Ports.SerialPort $port,115200; $p.ReadTimeout = 20000; $p.NewLine = "`n"; $p.Encoding = [Text.Encoding]::UTF8; $p.Open()
Start-Sleep -Milliseconds 200; $p.DiscardInBuffer(); $ok = 0; $weg = 0
foreach ($c in $cmds) {
  $n = 1; if ($c -match '^(.*)\*(\d+)$') { $c = $Matches[1]; $n = [int]$Matches[2] }
  for ($i = 0; $i -lt $n; $i++) {
    Senden $c
    try { $a = $p.ReadLine().Trim(); if ($a -like 'OK*') { $ok++ } else { $weg++ }; if ($n -eq 1 -or $a -notlike 'OK*') { "$c -> $a" } } catch { $weg++; "keine Antwort: $c" }
    Start-Sleep -Milliseconds $pause
  }
}
$p.Close(); "beantwortet $ok, ohne Antwort $weg"; if ($weg) { exit 1 }
