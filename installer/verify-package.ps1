$ErrorActionPreference = 'Stop'
$bin = Join-Path $env:WIX 'bin'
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
$files = @{Exe='SportsHub.exe';Mpv='libmpv-2.dll';Readme='README.md';License='LICENSE';Logo='assets/SportsHub.png'}
foreach ($id in $files.Keys) {
    $item = @(Get-ChildItem $inspect -Recurse -File -Filter $id)
    $original = Join-Path $payload $files[$id]
    if ($item.Count -ne 1 -or (Get-FileHash $item[0].FullName).Hash -ne (Get-FileHash $original).Hash) {
        throw "MSI content mismatch for $id"
    }
}
& "$PSScriptRoot/scan.ps1" -Path $inspect
$hash = (Get-FileHash $msi[0].FullName).Hash
"$hash  $($msi[0].Name)" | Set-Content "$out/SHA256SUMS.txt" -Encoding ASCII
"Installer SHA-256 $hash" | Out-File $env:GITHUB_STEP_SUMMARY -Append -Encoding utf8
