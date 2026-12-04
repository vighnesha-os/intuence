@echo off
rem Starts @NAME@ in QEMU, from the folder this file is in. START-HERE.txt says what it is.
rem It asks for no administrator rights. It installs, downloads and sends nothing. It writes only in
rem this folder: in run\, and the record, @LOG@.
setlocal EnableExtensions DisableDelayedExpansion
set "system=%SystemRoot%\System32"

rem The two halves of a start without a window, which this file starts itself, below.
if "%~1"=="--the-machine" goto the_machine
if "%~1"=="--its-end" goto its_end

set "window=yes"
if "%~1"=="" goto known
if "%~1"=="--headless" if "%~2"=="" set "window=no" & goto known
echo Usage: start.cmd [--headless]
echo   --headless  without a window, for a computer you reach from another one
goto stopped
:known

cd /d "%~dp0" 2>nul && goto here
echo This folder has no drive letter. Copy it to a place of your own, for example your Documents,
echo and start it there.
goto stopped
:here
title @NAME@

echo @NAME@ @VERSION@, a development snapshot
echo(
@CMD_LIMITS@
echo(
"%system%\fltmc.exe" >nul 2>nul && echo You started this as an administrator. It does not need that, and is better started without.

rem What the machine writes goes into run\, and the package's own files never change.
mkdir run 2>nul
2>nul (echo this folder can be written to>run\writable)
if not exist run\writable goto unwritable
del run\writable

rem A start has run\process open for as long as it lasts, and so has its QEMU. Windows opens it for
rem writing once, so a second start from this folder ends here. Only what Windows says to that is
rem hidden. An error in the start is shown.
set "alone="
set "status=1"
3>&2 2>nul (
    9>run\process call :start 2>&3
)
if defined alone goto over
echo(
echo It is already running from this folder. Close its window first.
goto stopped

:unwritable
echo(
echo This folder cannot be written to. Move it to a place of your own, for example your Documents,
echo and start it there.

:stopped
set "status=1"
echo(
echo @NAME@ was not started.
:over
if "%window%"=="yes" echo( & pause
exit /b %status%


rem ------------------------------------------------------------------------------------------------
:start
set "alone=yes"

rem The whole package, as it was made?
if exist MANIFEST.txt goto listed
echo The package's other files are not here. Unpack the whole ZIP file first, and start this from
echo the folder that comes out of it.
goto not_started
:listed
set "damaged="
for /f "usebackq eol=# tokens=1,*" %%h in ("MANIFEST.txt") do call :check "%%h" "%%i"
if defined damaged goto not_started

rem QEMU itself.
set "qemu="
for %%q in (qemu-system-x86_64.exe) do set "qemu=%%~$PATH:q"
if not defined qemu if exist "@CMD_FOLDER@\qemu-system-x86_64.exe" set "qemu=@CMD_FOLDER@\qemu-system-x86_64.exe"
if defined qemu goto found
echo(
echo It needs QEMU, a free program that runs a computer inside yours, and cannot find it: there is
echo no qemu-system-x86_64.exe in your PATH, nor in this folder:
echo   "@CMD_FOLDER@"
echo START-HERE.txt says how to get it.
goto not_started
:found
set "version="
for /f "tokens=4" %%v in ('^""%qemu%" --version^"') do if not defined version set "version=%%v"
if defined version goto versioned
echo(
echo This does not say which version of QEMU it is:
echo   "%qemu%"
goto not_started
:versioned
for /f "delims=." %%m in ("%version%") do set "major=%%m"
if %major% GEQ @X2APIC_SINCE@ goto new_enough
echo(
echo Your QEMU is %version%. Its software processor has no x2APIC, which @NAME@ needs. The first
echo one that has it is QEMU @X2APIC_SINCE@.0. Please get a newer QEMU.
goto not_started
:new_enough

rem QEMU's firmware: the files that QEMU itself comes with.
for %%q in ("%qemu%") do set "home=%%~dpq"
set "firmware="
if exist "%home%share\@CODE@" if exist "%home%share\@VARIABLES@" set "firmware=%home%share"
if defined firmware goto complete
echo(
echo QEMU is here, but not its UEFI firmware for x86-64, which @NAME@ starts from. This folder
echo does not have both @CODE@ and @VARIABLES@:
echo   "%home%share"
echo START-HERE.txt says how to get it.
goto not_started
:complete

rem The window that this QEMU has.
set "display=none"
if "%window%"=="no" goto shown
for %%k in (gtk sdl) do call :window %%k
if not "%display%"=="none" goto scaled
echo(
echo This QEMU has no window of its own. Without a window: start.cmd --headless
goto not_started
:scaled
rem The machine's screen is 1280 by 800, and a laptop's may have fewer rows. With this option the
rem picture follows the window's size, where this QEMU's own help lists it: of these two, for GTK's
rem alone. GTK's window then opens at 640 by 480, and the person makes it larger.
if not "%display%"=="gtk" goto shown
"%qemu%" -help 2>nul | "%system%\findstr.exe" /c:"zoom-to-fit=on" >nul && set "display=gtk,zoom-to-fit=on"
:shown

del /f /q run\test-disk.img run\@OWN_VARIABLES@ run\status 2>nul
copy /b /y @TEST_DISK@ run\@TEST_DISK@ >nul && copy /b /y "%firmware%\@VARIABLES@" run\@OWN_VARIABLES@ >nul && goto copied
echo(
echo The files that the machine writes to could not be copied into run\. Is the disk full?
goto not_started
:copied
"%system%\attrib.exe" -r run\@OWN_VARIABLES@
if exist @LOG@ move /y @LOG@ @LOG_BEFORE@ >nul

rem The machine. A comma inside a path is written twice for QEMU.
set "code=%firmware%\@CODE@"
set "code=%code:,=,,%"
set machine=^
@CMD_MACHINE@

echo QEMU: %version%. @NAME@ was tested with @TESTED@.
echo Processor: QEMU's software processor, which is much slower than your computer's own.
if "%window%"=="no" goto without_a_window
echo It is running in its own window. To leave, close that window.
if not "%display%"=="%display:zoom=%" echo Is its picture too small or too large? Change the window's size: it follows.
"%qemu%" %machine% -display %display% -monitor none -serial file:@LOG@ 2>run\qemu-said.txt
set "ended=%errorlevel%"
goto ended
:without_a_window
echo It is running without a window, and ends by itself. To leave before, press Ctrl+C.
.\start.cmd --its-end | .\start.cmd --the-machine
set "ended=1"
for /f %%s in (run\status) do set "ended=%%s"
:ended

if "%ended%"=="0" goto finished
echo(
echo QEMU stopped with an error. It said:
type run\qemu-said.txt
echo(
echo @NAME@ was tested with QEMU @TESTED@. Yours is %version%.
exit /b
:finished
"%system%\findstr.exe" /l /c:"@LAST_LINE@" @LOG@ >nul 2>nul || goto early
set "result="
for /f "delims=" %%r in ('^""%system%\findstr.exe" /b /l /c:"@VERDICT@" @LOG@^"') do set "result=%%r"
set "result=%result:~@VERDICT_LENGTH@%"
set "result=%result: proofs = checks %"
echo(
echo @NAME@ started, checked itself and finished. Its result:
echo   %result%
if "%result:~-28%"=="failed: speculation controls" echo   That check always fails on QEMU's software processor, which has no such controls.
echo The full record is in @LOG@, in this folder.
set "status=0"
exit /b
:early
echo(
echo It ended before @NAME@ had finished. If it was not you who closed it, please keep
echo @LOG@: it says how far it came.
if "%window%"=="yes" set "status=0"
exit /b

:not_started
echo(
echo @NAME@ was not started.
exit /b


rem One file of the manifest: its SHA-256, and its name.
:check
set "file=%~2"
set "file=%file:/=\%"
set "sum="
for /f "skip=1 delims=" %%s in ('^""%system%\certutil.exe" -hashfile "%file%" SHA256 2^>nul^"') do if not defined sum set "sum=%%s"
if not defined sum set "sum=none"
if /i "%sum: =%"=="%~1" exit /b
if not defined damaged echo( & echo These files are missing or damaged. Unpack the ZIP file again:
set "damaged=yes"
echo   %~2
exit /b

rem The first window of the two that this QEMU lists.
:window
if not "%display%"=="none" exit /b
"%qemu%" -display help 2>nul | "%system%\findstr.exe" /x /l /c:"%1" >nul && set "display=%1"
exit /b


rem Without a window, QEMU reads its commands from the other half, which says "quit" once the record
rem has its last line. The names below are the variables of the start above.
:the_machine
"%qemu%" %machine% -display none -monitor stdio -serial file:@LOG@ >nul 2>run\qemu-said.txt
(echo %errorlevel%)>run\status
exit /b
:its_end
if exist run\status exit /b
"%system%\findstr.exe" /l /c:"@LAST_LINE@" @LOG@ >nul 2>nul && (echo quit& exit /b)
rem A second, which nothing else counts where there is no keyboard.
"%system%\ping.exe" -n 2 127.0.0.1 >nul
goto its_end
