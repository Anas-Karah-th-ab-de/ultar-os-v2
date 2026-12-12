# PC side of Ultar's USB door on the TV box (ultar-init, src/diag.rs cmd_server): while Ultar runs, the box's OTG
# port is a USB serial port (CDC ACM, "Ultar OS") and each line sent to it runs in /system/bin/sh (on the box the
# root shell rootsh); the answer is STX, the output, ETX "RC=<status>" (time limit of the door: 120 s).
#
#   powershell -File tvbox-serial.ps1 "uname -a"                 # run one command, print its output
#   powershell -File tvbox-serial.ps1 -Pull /dev/fb0 -To fb.raw   # copy a file from the box (base64 over the line)
#   powershell -File tvbox-serial.ps1 -Push tool -To /android/ultar-tv/tool   # copy a file to the box
#   powershell -File tvbox-serial.ps1 -List                       # the serial ports Windows sees
#
# The exit code is the command's. Only for the owner's test box: the shell is root and asks for no password.
param(
  [string]$Cmd = "",
  [string]$Port = "",
  [string]$Pull = "",
  [string]$Push = "",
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
if (-not $Cmd -and -not $Pull -and -not $Push) { Write-Error "nothing to run"; exit 2 }

$sp = New-Object System.IO.Ports.SerialPort $Port, 115200, 'None', 8, 'One'
$sp.DtrEnable = $true; $sp.RtsEnable = $true; $sp.ReadBufferSize = 16MB; $sp.WriteBufferSize = 1MB
$sp.Open()
Start-Sleep -Milliseconds 300

# one command through the door: @{status; out}, $null when no end came in time
function Invoke-Door([string]$c) {
  $sp.DiscardInBuffer()
  # no "@<s>" time limit prefix: the gadget's tty takes "@" as its line-kill character (box, 11.12.2026);
  # the door's own limit is 120 s
  # leading blanks: the first characters of a line (up to 7 seen) are sometimes lost on the line (box, 11.12.2026)
  $sp.Write((" " * 24) + "$c`n")
  $buf = New-Object System.Text.StringBuilder
  $deadline = (Get-Date).AddSeconds($TimeoutS + 5)
  while ((Get-Date) -lt $deadline) {
    if ($sp.BytesToRead -gt 0) { [void]$buf.Append($sp.ReadExisting()) } else { Start-Sleep -Milliseconds 5; continue }
    $m = [regex]::Match($buf.ToString(), "\x02([\s\S]*?)\r*\n\x03RC=(-?\d+)\r*\n")
    if ($m.Success) { return @{ status = [int]$m.Groups[2].Value; out = $m.Groups[1].Value } }
  }
  return $null
}

try {
  # the line raw and without echo (a fresh boot has a cooked tty: echo, "@" kills the line, CR added)
  [void](Invoke-Door "/android/ultar-tv/busybox stty -F /dev/ttyGS0 raw -echo")
  if ($Push) {
    # base64 in lines of 1000 characters, each checked on the box, then decoded and checked by its MD5
    $B = "/android/ultar-tv/busybox"; $tmp = "/android/ultar-tv/.push.b64"
    $bytes = [IO.File]::ReadAllBytes((Resolve-Path $Push))
    $want = ([BitConverter]::ToString([Security.Cryptography.MD5]::Create().ComputeHash($bytes)) -replace '-', '').ToLower()
    $b64 = [Convert]::ToBase64String($bytes)
    [void](Invoke-Door "rm -f $tmp")
    $md5 = [Security.Cryptography.MD5]::Create()
    for ($o = 0; $o -lt $b64.Length; $o += 1000) {
      $part = $b64.Substring($o, [math]::Min(1000, $b64.Length - $o))
      $pm = ([BitConverter]::ToString($md5.ComputeHash([Text.Encoding]::ASCII.GetBytes("$part`n"))) -replace '-', '').ToLower()
      $ok = $false
      for ($try = 0; $try -lt 6 -and -not $ok; $try++) {
        # each line is checked on the box before it is added: lines lose characters now and then
        $r = Invoke-Door "echo $part > $tmp.p; $B md5sum $tmp.p | $B grep -q $pm && cat $tmp.p >> $tmp && echo PIECE-OK"
        $ok = $r -and $r.out -match 'PIECE-OK'
      }
      if (-not $ok) { Write-Error "push stopped at $o"; exit 6 }
    }
    $r = Invoke-Door "$B base64 -d $tmp > '$To' && rm -f $tmp && $B md5sum '$To'"
    if (-not $r -or $r.out -notmatch $want) { Write-Error ("push of $Push not verified: " + $r.out); exit 7 }
    "pushed $Push -> $To ($($bytes.Length) bytes, md5 ok)"
    exit 0
  }
  if ($Pull) {
    # in pieces of 3 KiB, each checked by its MD5 and asked again when the line lost bytes
    $B = "/android/ultar-tv/busybox"
    $r = Invoke-Door "$B wc -c < '$Pull'"
    # the door's status is -1 on this box even when the command worked: the answer itself decides
    if (-not $r) { Write-Error "cannot read ${Pull}"; exit 4 }
    $size = [long](($r.out -split "`r?`n" | Where-Object { $_ -match '^\d+$' } | Select-Object -Last 1))
    $piece = 3072; $count = [math]::Ceiling($size / $piece)
    $md5 = [Security.Cryptography.MD5]::Create()
    $ms = New-Object IO.MemoryStream
    for ($i = 0; $i -lt $count; $i++) {
      $ok = $false
      for ($try = 0; $try -lt 5 -and -not $ok; $try++) {
        $r = Invoke-Door "rm -f /android/ultar-tv/.piece; $B dd if='$Pull' bs=$piece skip=$i count=1 2>/dev/null > /android/ultar-tv/.piece && $B md5sum /android/ultar-tv/.piece && $B base64 /android/ultar-tv/.piece"
        if (-not $r) { continue }
        $lines = $r.out -split "`r?`n"
        $want = (($lines | Where-Object { $_ -match '^[0-9a-f]{32} ' } | Select-Object -First 1) -split ' ')[0]
        $b64 = ($lines | Where-Object { $_ -match '^[A-Za-z0-9+/=]+$' -and $_ -notmatch '^[0-9a-f]{32}$' }) -join ''
        try { $bytes = [Convert]::FromBase64String($b64) } catch { continue }
        $got = ([BitConverter]::ToString($md5.ComputeHash($bytes)) -replace '-', '').ToLower()
        if ($got -eq $want) { $ms.Write($bytes, 0, $bytes.Length); $ok = $true }
      }
      if (-not $ok) { Write-Error "piece $i of $Pull failed 5 times"; exit 5 }
    }
    $dest = if ($To) { $To } else { Split-Path -Leaf $Pull }
    [IO.File]::WriteAllBytes($dest, $ms.ToArray())
    "pulled $Pull -> $dest ($size bytes)"
    exit 0
  }
  $r = Invoke-Door $Cmd
} finally { $sp.Close() }
if (-not $r) { Write-Error "no end of the command within $TimeoutS s"; exit 3 }
$r.out.TrimEnd()
exit $r.status
