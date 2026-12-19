# ESP32-HID-Bruecke (COM15, sonst ESP_PORT): sendet Befehlszeilen an die Tastatur/Maus am G1, z. B.  .\esp.ps1 "K down" "K enter"
# Befehle: T <text> | K <taste>[+<taste>] | M dx dy | C [l|r] | P ; Taste mehrfach: "K down*3"
param([Parameter(Position=0, ValueFromRemainingArguments=$true)][string[]]$cmds)
$pause = 350; if ($env:ESP_PAUSE) { $pause = [int]$env:ESP_PAUSE }
$port = "COM15"; if ($env:ESP_PORT) { $port = $env:ESP_PORT }
$p = New-Object System.IO.Ports.SerialPort $port,115200; $p.ReadTimeout = 3000; $p.NewLine = "`n"; $p.Open()
Start-Sleep -Milliseconds 200; $p.DiscardInBuffer()
foreach ($c in $cmds) {
  $n = 1; if ($c -match '^(.*)\*(\d+)$') { $c = $Matches[1]; $n = [int]$Matches[2] }
  for ($i = 0; $i -lt $n; $i++) { $p.WriteLine($c); try { [void]$p.ReadLine() } catch { "keine Antwort: $c" }; Start-Sleep -Milliseconds $pause }
}
$p.Close()
