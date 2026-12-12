@echo off
rem ===========================================================================
rem  Bamboo Fist: Legend of the Misty Valley - portable launcher
rem  * needs no administrator rights and installs nothing
rem  * uses only paths relative to this file; settings, saves and logs are
rem    written to the config\, saves\ and logs\ folders next to it
rem  Usage:  Play.bat [--windowed] [--res 1920x1080] [--preset low|medium|high|ultra]
rem                   [--new-game] [--skip-intro]
rem ===========================================================================
setlocal EnableExtensions EnableDelayedExpansion
title Bamboo Fist - Launcher
cd /d "%~dp0"

set "GAME_EXE=BambooFist.exe"
set "MISSING="

if not exist "%GAME_EXE%" (
    echo.
    echo [ERROR] "%GAME_EXE%" was not found in:
    echo         %CD%
    echo         Extract the whole ZIP archive first ^(do not run the game from inside the ZIP^),
    echo         then start Play.bat from the extracted folder.
    goto :fail
)

for %%F in (
    "assets\models\characters\bao.glb"
    "assets\models\characters\iron_tusk.glb"
    "assets\models\env\colliders.json"
    "assets\models\env\temple_hall.glb"
    "assets\audio\music\menu.ogg"
    "assets\audio\sfx\hit_light.ogg"
    "assets\audio\ambient\wind.ogg"
    "assets\fonts\title.ttf"
    "assets\fonts\body.ttf"
) do (
    if not exist "%%~F" set "MISSING=!MISSING! %%~F"
)
if defined MISSING (
    echo.
    echo [ERROR] Game data is incomplete. These files are missing:
    for %%M in (!MISSING!) do echo         %%M
    echo         Re-extract the full ZIP so the "assets" folder sits next to %GAME_EXE%.
    goto :fail
)

rem The game stores its settings, saves and logs next to the executable: check that we may write here.
for %%D in (logs config saves) do if not exist "%%D" mkdir "%%D" 2>nul
>"logs\.write_test" echo ok 2>nul
if not exist "logs\.write_test" (
    echo.
    echo [ERROR] Cannot write to "%CD%\logs".
    echo         Move the game folder somewhere you own, e.g. your Documents or Desktop folder
    echo         ^(not "C:\Program Files"^), then try again. No admin rights are needed.
    goto :fail
)
del /q "logs\.write_test" >nul 2>&1
del /q "logs\crash.log" >nul 2>&1
del /q "logs\startup_error.txt" >nul 2>&1

set "BAMBOO_FIST_HOME=%CD%"
echo Starting Bamboo Fist... ^(this window closes when the game exits^)
"%GAME_EXE%" %*
set "CODE=%ERRORLEVEL%"
if "%CODE%"=="0" goto :ok

rem ---- the game failed: try the other graphics backend once if it could not create a GPU device
set "GPU_ISSUE="
if exist "logs\crash.log" (
    findstr /i /c:"Unable to find a GPU" /c:"adapter" /c:"RequestDeviceError" /c:"surface" "logs\crash.log" >nul 2>&1 && set "GPU_ISSUE=1"
)
if defined GPU_ISSUE if not defined WGPU_BACKEND (
    echo.
    echo [WARN] The graphics device could not be started with the default backend.
    echo        Retrying with Vulkan...
    set "WGPU_BACKEND=vulkan"
    del /q "logs\crash.log" >nul 2>&1
    "%GAME_EXE%" %*
    set "CODE=!ERRORLEVEL!"
    if "!CODE!"=="0" goto :ok
)

echo.
echo [ERROR] The game stopped with exit code %CODE%.
if exist "logs\startup_error.txt" (
    echo.
    type "logs\startup_error.txt"
)
if exist "logs\crash.log" (
    echo.
    echo ---- first lines of logs\crash.log ----
    set /a N=0
    for /f "usebackq delims=" %%L in ("logs\crash.log") do (
        set /a N+=1
        if !N! LEQ 12 echo %%L
    )
)
if defined GPU_ISSUE (
    echo.
    echo Hint: update your graphics driver. The game needs a GPU with DirectX 12 or Vulkan support.
    echo       You can also try:  Play.bat --preset low --windowed
)
echo.
echo Full details: "%CD%\logs\game.log" and "%CD%\logs\crash.log"
goto :fail

:ok
endlocal
exit /b 0

:fail
echo.
pause
endlocal
exit /b 1
