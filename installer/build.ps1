param(
    [Parameter(Mandatory)] [string]$WixBin,
    [Parameter(Mandatory)] [string]$Payload,
    [Parameter(Mandatory)] [string]$Destination
)
$ErrorActionPreference = "Stop"
$version = (Get-Content "$PSScriptRoot/../Cargo.toml" | Select-String '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
$folder = (New-Item -ItemType Directory -Force -Path $Destination).FullName
$payloadPath = (Resolve-Path $Payload).Path
$art = New-Item -ItemType Directory -Force -Path (Join-Path $payloadPath "assets")
Copy-Item "$PSScriptRoot/../assets/SportsHub.ico","$PSScriptRoot/../assets/SportsHub.png" -Destination $art.FullName -Force
$object = Join-Path $folder "SportsHub.wixobj"
& "$WixBin/candle.exe" -nologo "-dVersion=$version" "-dPayload=$payloadPath" -out $object "$PSScriptRoot/SportsHub.wxs"
if ($LASTEXITCODE) { throw "WiX compilation failed" }
& "$WixBin/light.exe" -nologo -sval -spdb -out "$folder/SportsHub-$version-x64.msi" $object
if ($LASTEXITCODE) { throw "MSI linking failed" }
