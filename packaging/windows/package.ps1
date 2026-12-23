$ErrorActionPreference = "Stop"
$root = Split-Path (Split-Path $PSScriptRoot)
$version = (Select-String -Path "$root/crates/launcher/Cargo.toml" -Pattern '^version = "(.*)"').Matches[0].Groups[1].Value
$out = "$root/target/release/bundle/windows"
New-Item -ItemType Directory -Force -Path $out | Out-Null
Copy-Item "$root/target/release/vendetta.exe" "$out/Vendetta.exe" -Force
Compress-Archive -Force -Path "$out/Vendetta.exe" -DestinationPath "$out/Vendetta_${version}_windows_x64_portable.zip"

$makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
if (-not $makensis) { $makensis = "${env:ProgramFiles(x86)}\NSIS\makensis.exe" }
& $makensis "/DVERSION=$version" "/DBINARY=$out\Vendetta.exe" "/DICON=$root\packaging\icons\icon.ico" "/DOUTPUT=$out\Vendetta_${version}_windows_x64_setup.exe" "$PSScriptRoot\installer.nsi"
if ($LASTEXITCODE -ne 0) { throw "makensis failed" }
Remove-Item "$out/Vendetta.exe"
