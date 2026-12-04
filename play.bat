@echo off
chcp 65001 >nul
if exist "%~dp0target\release\bastion_clash_td.exe" (
    start "" "%~dp0target\release\bastion_clash_td.exe"
) else (
    cargo run --manifest-path "%~dp0Cargo.toml" --release --offline
)
