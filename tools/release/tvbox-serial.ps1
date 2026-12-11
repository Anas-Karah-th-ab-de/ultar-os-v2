# PC side of the TV box's serial command line (tools/release/build-tvbox.sh, "USB debug bridge"): while Ultar runs,
# the box's OTG port is a USB serial port (CDC ACM) and a root shell runs each line sent to it.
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
  # the box: a USB serial device of Rockchip (VID 2207) or Google's gadget default (VID 18D1)
  $ports = Get-CimInstance Win32_PnPEntity | Where-Object { $_.Name -match '\(COM\d+\)' }
  $box = $ports | Where-Object { $_.PNPDeviceID -match 'VID_2207|VID_18D1|VID_0BB4' } | Select-Object -First 1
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
$sp.NewLine = "`n"; $sp.ReadTimeout = 1000; $sp.DtrEnable = $true; $sp.RtsEnable = $true
$sp.Open()
try {
  $sp.DiscardInBuffer()
  $sp.Write("$Cmd`n")
  $out = New-Object System.Text.StringBuilder
  $deadline = (Get-Date).AddSeconds($TimeoutS)
  $status = $null
  while ((Get-Date) -lt $deadline) {
    try { $line = $sp.ReadLine() } catch [System.TimeoutException] { continue }
    $line = $line.TrimEnd("`r")
    if ($line -match '^@@END (\d+)$') { $status = [int]$Matches[1]; break }
    [void]$out.AppendLine($line)
  }
} finally { $sp.Close() }
if ($null -eq $status) { Write-Error "no end of the command within $TimeoutS s"; exit 3 }
if ($Pull) {
  $dest = if ($To) { $To } else { Split-Path -Leaf $Pull }
  [IO.File]::WriteAllBytes($dest, [Convert]::FromBase64String(($out.ToString() -replace '\s', '')))
  "pulled $Pull -> $dest"
} else {
  $out.ToString().TrimEnd()
}
exit $status
