param([string]$WixBin)
$ErrorActionPreference = 'Stop'
$candidates = @(
    if ($WixBin) { $WixBin }
    elseif ($env:WIX) { Join-Path $env:WIX 'bin' }
    if (!$WixBin) {
        if (${env:ProgramFiles(x86)}) {
            Join-Path ${env:ProgramFiles(x86)} 'WiX Toolset v3.14/bin'
        }
        $candle = Get-Command candle.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($candle) { Split-Path $candle.Source -Parent }
    }
)
foreach ($dir in $candidates) {
    $missing = @('candle.exe','light.exe','dark.exe' | Where-Object {
        !(Test-Path -LiteralPath (Join-Path $dir $_) -PathType Leaf)
    })
    if (!$missing.Count) { return (Resolve-Path -LiteralPath $dir).Path }
}
throw 'WiX 3 is missing or incomplete. Expected candle.exe, light.exe and dark.exe in one directory.'
