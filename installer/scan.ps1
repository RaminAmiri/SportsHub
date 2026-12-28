param([Parameter(Mandatory)][string]$Path)
$ErrorActionPreference = 'Stop'
$target = (Resolve-Path -LiteralPath $Path).Path
function Assert-DefenderReady {
    $status = Get-MpComputerStatus
    if (!$status.AntivirusEnabled -or !$status.RealTimeProtectionEnabled -or
        !$status.AMServiceEnabled -or $null -eq $status.AntivirusSignatureAge -or
        $status.AntivirusSignatureAge -gt 2) {
        throw 'Current active Microsoft Defender protection required.'
    }
    Write-Host "Defender intelligence $($status.AntivirusSignatureVersion)"
    # A detection may already have been remediated before the custom scan.
    if (Get-MpThreatDetection | Where-Object { $_.InitialDetectionTime -ge (Get-CimInstance Win32_OperatingSystem).LastBootUpTime }) {
        throw 'Defender recorded a detection on this runner. Review required.'
    }
}
Assert-DefenderReady
$scanner = Join-Path $env:ProgramFiles 'Windows Defender/MpCmdRun.exe'
& $scanner -Scan -ScanType 3 -File $target
if ($LASTEXITCODE -ne 0) { throw "Defender scan failed ($LASTEXITCODE)" }
Assert-DefenderReady
if (!(Test-Path -LiteralPath $target)) { throw 'Scan target missing' }
