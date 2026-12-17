@echo off
setlocal
set "VX_EXE="
for %%V in (vx.exe) do set "VX_EXE=%%~$PATH:V"
for %%V in ("%USERPROFILE%\.local\bin\vx.exe" "%USERPROFILE%\.vx\bin\vx.exe" "%USERPROFILE%\.cargo\bin\vx.exe" "%LOCALAPPDATA%\Microsoft\WinGet\Links\vx.exe") do if not defined VX_EXE if exist "%%~V" set "VX_EXE=%%~V"
if not defined VX_EXE (
  echo VX is required.
  pause
  exit /b 1
)
pushd "%~dp0..\.." || exit /b 1
"%VX_EXE%" cargo build --locked --target-dir target
if errorlevel 1 goto failed
cd sdk
if not exist index.js (
  "%VX_EXE%" node npm.cjs ci --ignore-scripts --no-audit --no-fund
  if errorlevel 1 goto failed
  "%VX_EXE%" node npm.cjs run build
  if errorlevel 1 goto failed
)
"%VX_EXE%" node ../examples/shared/server.mjs "%~1"
if errorlevel 1 goto failed
popd
exit /b 0
:failed
popd
pause
exit /b 1
