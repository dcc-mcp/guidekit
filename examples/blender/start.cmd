@echo off
setlocal
set "VX_EXE="
for %%V in (vx.exe) do set "VX_EXE=%%~$PATH:V"
for %%V in ("%USERPROFILE%\.local\bin\vx.exe" "%USERPROFILE%\.vx\bin\vx.exe" "%USERPROFILE%\.cargo\bin\vx.exe" "%LOCALAPPDATA%\Microsoft\WinGet\Links\vx.exe") do if not defined VX_EXE if exist "%%~V" set "VX_EXE=%%~V"
if not defined VX_EXE (
    echo VX missing. Install VX from https://github.com/loonghao/vx and retry. 1>&2
    if "%~1"=="" pause
    exit /b 1
)
pushd "%~dp0" || exit /b 1
"%VX_EXE%" cargo build --locked --manifest-path "..\..\Cargo.toml" --target-dir "..\..\target"
if errorlevel 1 goto done
"%VX_EXE%" uv run --managed-python -p 3.13 python launch.py %*
:done
set "RESULT=%ERRORLEVEL%"
popd
if not "%RESULT%"=="0" if "%~1"=="" pause
exit /b %RESULT%
