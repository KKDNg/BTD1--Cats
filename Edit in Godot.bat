@echo off
rem Opens the project in the Godot editor.
set GODOT=%~dp0..\Godot\Godot_v4.6-stable_win64.exe
start "" "%GODOT%" --editor --path "%~dp0godot"
