param(
    [Parameter(Mandatory)][string]$Extracted,
    [Parameter(Mandatory)][string]$Payload,
    [Parameter(Mandatory)][string]$Manifest,
    [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ScannedExeHash
)
$ErrorActionPreference = 'Stop'
$files = @{
    'File/Exe' = 'SportsHub.exe'
    'File/Mpv' = 'libmpv-2.dll'
    'File/Readme' = 'README.md'
    'File/License' = 'LICENSE'
    'File/Logo' = 'assets/SportsHub.png'
    'Icon/SportsHub.ico' = 'assets/SportsHub.ico'
}
$xml = New-Object System.Xml.XmlDocument
$xml.XmlResolver = $null
$xml.Load((Resolve-Path -LiteralPath $Manifest).Path)
if ($xml.SelectNodes("//*[local-name()='CustomAction' or local-name()='Binary']").Count) {
    throw 'Unexpected executable installer action or embedded binary'
}
$entries = $xml.SelectNodes("//*[local-name()='File' or local-name()='Icon']")
if ($entries.Count -ne $files.Count) { throw 'Unexpected installer manifest size' }
$seen = @{}
foreach ($entry in $entries) {
    $key = $entry.LocalName + '/' + $entry.GetAttribute('Id')
    if (!$files.ContainsKey($key) -or $seen.ContainsKey($key)) { throw "Unexpected entry $key" }
    $seen[$key] = $true
    if ($entry.LocalName -eq 'File' -and $entry.GetAttribute('Name') -cne (Split-Path $files[$key] -Leaf)) {
        throw "Unexpected installed filename for $key"
    }
}
$items = @(Get-ChildItem -LiteralPath $Extracted -File -Force -Recurse)
if ($items.Count -ne $files.Count) { throw 'Unexpected extracted file count' }
foreach ($key in $files.Keys) {
    $original = Join-Path $Payload $files[$key]
    $actual = Join-Path $Extracted $key
    $hash = (Get-FileHash -LiteralPath $actual -Algorithm SHA256).Hash
    if ($hash -ne (Get-FileHash -LiteralPath $original -Algorithm SHA256).Hash) {
        throw "MSI content mismatch for $key"
    }
    if ($key -eq 'File/Exe' -and $hash -ne $ScannedExeHash) {
        throw 'Installer executable differs from the scanned build'
    }
}
