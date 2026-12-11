@echo off
rem Ultar OS replaces Android on the MXQ box (docs/integration/tv-box-rk3128.md), written in the Rockchip loader mode
rem with Android_Console_Tool (RKDevTool's console tool) – no adb, no Android needed:
rem   boot partition   (0x16000)  boot-ultar.img    ramdisk: mounts the system partition, binds /data, starts ultar-init
rem   system partition (0x96000)  ultar-system.img  the Ultar tree (ext4, label ultar-tv)
rem Bootloader, trust, kernel, resource and userdata stay; the sector numbers are those of the ZQ01F firmware's
rem parameter (Waldo Pulanco, 2022-09-09). Back to Android: flash its boot.img and system.img again.
rem Usage: tvbox-flash.bat <dir with boot-ultar.img and ultar-system.img> <dir with Android_Console_Tool.exe>
rem Box into the loader mode: power off, hold the reset button in the AV socket, plug the USB cable, release.
setlocal
set IMG=%~f1
set TOOL=%~f2
if "%IMG%"=="" goto usage
if "%TOOL%"=="" goto usage
if not exist "%IMG%\boot-ultar.img" goto usage
if not exist "%IMG%\ultar-system.img" goto usage
if not exist "%TOOL%\Android_Console_Tool.exe" goto usage
set LOG=%IMG%\tvbox-flash.log
cd /d "%TOOL%"
echo ==== TVBOX-FLASH %date% %time% > "%LOG%"
echo Warte auf die Box im Loader-Modus (max 15 Min) ...
set /a N=0
:wait
Android_Console_Tool ld > "%TEMP%\rkld.txt" 2>&1
findstr /i "Loader" "%TEMP%\rkld.txt" >nul && goto go
set /a N+=2
if %N% GEQ 900 (echo TIMEOUT >> "%LOG%" & goto fail)
ping -n 3 127.0.0.1 >nul
goto wait
:go
type "%TEMP%\rkld.txt" >> "%LOG%"
echo [boot 0x16000] >> "%LOG%"
Android_Console_Tool wl 0x16000 "%IMG%\boot-ultar.img" >> "%LOG%" 2>&1 || goto fail
echo [system 0x96000] >> "%LOG%"
Android_Console_Tool wl 0x96000 "%IMG%\ultar-system.img" >> "%LOG%" 2>&1 || goto fail
echo [rd] >> "%LOG%"
Android_Console_Tool rd >> "%LOG%" 2>&1
echo ==== ALLES OK >> "%LOG%"
echo TVBOX-FLASH: ALLES OK - die Box startet Ultar.
exit /b 0
:fail
echo ==== FEHLER >> "%LOG%"
echo TVBOX-FLASH: FEHLER - siehe %LOG%
exit /b 1
:usage
echo Aufruf: tvbox-flash.bat ^<Ordner mit boot-ultar.img und ultar-system.img^> ^<Ordner mit Android_Console_Tool.exe^>
exit /b 2
