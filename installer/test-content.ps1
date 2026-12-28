param([switch]$TestWix, [string]$WixBin)
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) ("sportshub-test-" + [guid]::NewGuid())
$manifest = Join-Path $root 'sample.xml'
$payload = Join-Path $root 'payload'
$extracted = Join-Path $root 'extract'
foreach ($folder in "$payload/assets","$extracted/File","$extracted/Icon") {
    New-Item -ItemType Directory -Path $folder -Force | Out-Null
}
try {
    $xml = '<Wix xmlns="http://schemas.microsoft.com/wix/2006/wi"><Icon Id="SportsHub.ico"/>'
    $map = @{Exe='SportsHub.exe';Mpv='libmpv-2.dll';Readme='README.md';License='LICENSE';Logo='assets/SportsHub.png'}
    foreach ($id in $map.Keys) {
        $name = Split-Path $map[$id] -Leaf
        $xml += '<File Id="' + $id + '" Name="' + $name + '"/>'
        Set-Content (Join-Path $payload $map[$id]) $id
        Set-Content "$extracted/File/$id" $id
    }
    Set-Content "$payload/assets/SportsHub.ico" 'icon'
    Set-Content "$extracted/Icon/SportsHub.ico" 'icon'
    Set-Content $manifest ($xml + '</Wix>')
    $argsForCheck = @{Manifest=$manifest;Payload=$payload;Extracted=$extracted;ScannedExeHash=(Get-FileHash "$extracted/File/Exe").Hash}
    function Assert-Rejected([string]$reason) {
        try { & "$PSScriptRoot/check-content.ps1" @argsForCheck }
        catch {
            if ($_.Exception.Message -like "$reason*") { return }
            throw
        }
        throw "Accepted invalid fixture: $reason"
    }
    & "$PSScriptRoot/check-content.ps1" @argsForCheck
    if ($TestWix) {
        # Exercise the real toolchain with text fixtures. Never install or upload this package.
        $bin = & "$PSScriptRoot/wix-tools.ps1" -WixBin $WixBin
        $out = Join-Path $root 'fixture package'
        $unpacked = Join-Path $root 'fixture files'
        $wxs = Join-Path $root 'fixture.wxs'
        & "$PSScriptRoot/build.ps1" -WixBin $bin -Payload $payload -Destination $out
        $msi = @(Get-ChildItem $out -File -Filter '*.msi')
        if ($msi.Count -ne 1) { throw 'Expected one sample installer' }
        & "$bin/dark.exe" -nologo -x $unpacked $msi[0].FullName -o $wxs
        if ($LASTEXITCODE) { throw 'Sample MSI extraction failed' }
        & "$PSScriptRoot/check-content.ps1" -Extracted $unpacked -Payload $payload -Manifest $wxs -ScannedExeHash $argsForCheck.ScannedExeHash
        Write-Host 'WiX successfully built and verified a temporary installer using text samples.'
        Set-Content "$payload/assets/SportsHub.ico" 'icon'
        Set-Content "$payload/assets/SportsHub.png" 'Logo'
    }
    Set-Content $manifest ($xml + '<CustomAction Id="Unexpected"/></Wix>')
    Assert-Rejected 'Unexpected executable installer action'
    Set-Content $manifest ($xml.Replace('SportsHub.exe','Other.exe') + '</Wix>')
    Assert-Rejected 'Unexpected installed filename'
    Set-Content $manifest ($xml + '</Wix>')
    Set-Content "$extracted/extra" 'extra'
    Assert-Rejected 'Unexpected extracted file count'
    Remove-Item -LiteralPath "$extracted/extra"
    Set-Content "$extracted/Icon/SportsHub.ico" 'modified'
    Assert-Rejected 'MSI content mismatch'
    Set-Content "$extracted/Icon/SportsHub.ico" 'icon'
    Set-Content "$extracted/File/Exe" 'changed after scan'
    Set-Content "$payload/SportsHub.exe" 'changed after scan'
    Assert-Rejected 'Installer executable differs'
    Write-Host 'Installer checks passed with one valid and five invalid samples.'
} finally {
    $resolved = (Resolve-Path -LiteralPath $root).Path
    if ($resolved -eq $root -and (Split-Path $resolved -Leaf) -match '^sportshub-test-[0-9a-f-]{36}$') {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
