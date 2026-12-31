# Makes Release\GlowUISetup.exe. You need Rust: https://rustup.rs
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

# Without this, the names of folders on your PC end up inside the program.
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$HOME\.cargo" }
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$PSScriptRoot=glowui$([char]0x1f)--remap-path-prefix=$cargo=cargo"
Remove-Item Env:GLOWUI_HELPER, Env:GLOWUI_DEV -ErrorAction Ignore

# The helper first, because GlowUI.exe has it inside.
foreach ($part in 'glowui-helper', 'glowui') {
    cargo build --release --package $part
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
}
New-Item -ItemType Directory -Force Release | Out-Null
Copy-Item target\release\glowui.exe Release\GlowUISetup.exe -Force
Get-Item Release\GlowUISetup.exe | Select-Object Name, @{ Name = 'MB'; Expression = { [math]::Round($_.Length / 1MB, 1) } }
