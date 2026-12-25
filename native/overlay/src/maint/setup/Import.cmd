@echo off
rem Chat Manager: import this setup. A window shows everything it would write;
rem nothing is written until you press Import there.
rem Deferred: DEFERRED.md "Signing chatq-overlay.exe"
set "said="
for /f "delims=" %%l in ('call "%~dp0chatq-overlay.exe" --version') do set "said=%%l"
if not defined said goto blocked
start "" "%~dp0chatq-overlay.exe" --settings import "%~dp0." %*
exit /b 0
:blocked
echo.
echo Windows did not let chatq-overlay.exe run, so nothing was imported.
echo If Windows said "An Application Control policy has blocked this file",
echo Smart App Control blocked it: Chat Manager's exe is not signed yet.
echo Turn Smart App Control off (Windows Security ^> App ^& browser control ^>
echo Smart App Control settings), then run Import.cmd again. Some Windows
echo builds cannot turn it back on without a reset.
echo If an antivirus quarantined the file, restore it there instead.
echo.
pause
exit /b 1
