@echo off
rem Build Dummy Thicc: asks to pull first, builds the app installer, thicc and thicc-mcp, then offers to install and start it.
cd /d "%~dp0"
node scripts\build.mjs %*
pause
