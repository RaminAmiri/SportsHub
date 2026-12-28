$ErrorActionPreference = 'Stop'
$bin = & "$PSScriptRoot/wix-tools.ps1"
$payload = Join-Path $env:RUNNER_TEMP 'payload'
$out = Join-Path $env:RUNNER_TEMP 'installer'
$inspect = Join-Path $env:RUNNER_TEMP 'inspect'
& "$PSScriptRoot/scan.ps1" -Path $payload
& "$PSScriptRoot/build.ps1" -WixBin $bin -Payload $payload -Destination $out
$msi = @(Get-ChildItem $out -File -Filter '*.msi')
if ($msi.Count -ne 1) { throw 'Expected one MSI' }
& "$PSScriptRoot/scan.ps1" -Path $msi[0].FullName
& "$bin/dark.exe" -nologo -x $inspect $msi[0].FullName -o "$env:RUNNER_TEMP/inspect.wxs"
if ($LASTEXITCODE) { throw 'MSI extraction failed' }
& "$PSScriptRoot/check-content.ps1" -Extracted $inspect -Payload $payload -Manifest "$env:RUNNER_TEMP/inspect.wxs" -ScannedExeHash $env:SCANNED_EXE_HASH
& "$PSScriptRoot/scan.ps1" -Path $inspect
$hash = (Get-FileHash $msi[0].FullName).Hash
"$hash  $($msi[0].Name)" | Set-Content "$out/SHA256SUMS.txt" -Encoding ASCII
"Installer SHA-256 $hash" | Out-File $env:GITHUB_STEP_SUMMARY -Append -Encoding utf8
