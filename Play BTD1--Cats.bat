@echo off
rem Starts the game. Expects Godot 4.6 at ..\Godot\Godot_v4.6-stable_win64.exe
rem (next to this repo folder). Change GODOT below if yours is elsewhere.
set GODOT=%~dp0..\Godot\Godot_v4.6-stable_win64.exe
if not exist "%GODOT%" (
  echo Could not find Godot at %GODOT%
  pause
  exit /b 1
)
if not exist "%~dp0godot\.godot\extension_list.cfg" (
  echo First run: preparing the project, this takes a few seconds...
  "%GODOT%" --headless --path "%~dp0godot" --import
)
start "" "%GODOT%" --path "%~dp0godot"
