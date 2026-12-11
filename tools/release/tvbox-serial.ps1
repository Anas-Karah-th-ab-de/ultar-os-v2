# PC side of Ultar's USB door on the TV box (ultar-init, src/diag.rs cmd_server): while Ultar runs, the box's OTG
# port is a USB serial port (CDC ACM, "Ultar OS") and each line sent to it runs in /system/bin/sh (on the box the
# root shell rootsh); the answer is STX, the output, ETX "RC=<status>" (time limit of the door: 120 s).
#
#   powershell -File tvbox-serial.ps1 "uname -a"                 # run one command, print its output
#   powershell -File tvbox-serial.ps1 -Pull /dev/fb0 -To fb.raw   # copy a file from the box (base64 over the line)
#   powershell -File tvbox-serial.ps1 -List                       # the serial ports Windows sees
#
# The exit code is the command's. Only for the owner's test box: the shell is root and asks for no password.
param(
  [string]$Cmd = "",
  [string]$Port = "",
  [string]$Pull = "",
  [string]$To = "",
  [int]$TimeoutS = 60,
  [switch]$List
)
$ErrorActionPreference = "Stop"

function Find-Port {
  # the box: Ultar's gadget (VID 1209 PID 0001, product "Ultar OS")
  $ports = Get-CimInstance Win32_PnPEntity | Where-Object { $_.Name -match '\(COM\d+\)' }
  $box = $ports | Where-Object { $_.PNPDeviceID -match 'VID_1209&PID_0001' } | Select-Object -First 1
  if (-not $box) { return $null }
  return ([regex]'\(COM\d+\)').Match($box.Name).Value.Trim('(', ')')
}

if ($List) {
  Get-CimInstance Win32_PnPEntity | Where-Object { $_.Name -match '\(COM\d+\)' } |
    ForEach-Object { "{0}  {1}" -f $_.Name, $_.PNPDeviceID }
  exit 0
}
if (-not $Port) { $Port = Find-Port }
if (-not $Port) { Write-Error "no serial port of the TV box (is Ultar running, USB connected?)"; exit 2 }
if ($Pull) { $Cmd = "/android/ultar-tv/busybox base64 '$Pull'" }
if (-not $Cmd) { Write-Error "nothing to run"; exit 2 }

$sp = New-Object System.IO.Ports.SerialPort $Port, 115200, 'None', 8, 'One'
$sp.DtrEnable = $true; $sp.RtsEnable = $true
$sp.Open()
try {
  Start-Sleep -Milliseconds 300
  $sp.DiscardInBuffer()
  # no "@<s>" time limit prefix: the gadget's tty takes "@" as its line-kill character (box, 11.12.2026);
  # the door's own limit is 120 s
  $sp.Write("$Cmd`n")
  $buf = New-Object System.Text.StringBuilder
  $deadline = (Get-Date).AddSeconds($TimeoutS + 5)
  $status = $null
  while ((Get-Date) -lt $deadline) {
    if ($sp.BytesToRead -gt 0) { [void]$buf.Append($sp.ReadExisting()) } else { Start-Sleep -Milliseconds 50 }
    $m = [regex]::Match($buf.ToString(), "\x02([\s\S]*)\r\n\x03RC=(-?\d+)\r\n")
    if ($m.Success) { $status = [int]$m.Groups[2].Value; $out = $m.Groups[1].Value; break }
  }
} finally { $sp.Close() }
if ($null -eq $status) { Write-Error "no end of the command within $TimeoutS s"; exit 3 }
if ($Pull) {
  $dest = if ($To) { $To } else { Split-Path -Leaf $Pull }
  $b64 = ($out -split "`r?`n" | Where-Object { $_ -match '^[A-Za-z0-9+/=]+$' }) -join ''
  [IO.File]::WriteAllBytes($dest, [Convert]::FromBase64String($b64))
  "pulled $Pull -> $dest"
} else {
  $out.TrimEnd()
}
exit $status
