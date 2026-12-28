param([Parameter(Mandatory)][string]$Path)
$ErrorActionPreference = 'Stop'
$target = (Resolve-Path -LiteralPath $Path).Path
function Get-ReadinessIssues {
    $status = Get-MpComputerStatus
    $prefs = Get-MpPreference
    foreach ($name in 'AMServiceEnabled','AntivirusEnabled','RealTimeProtectionEnabled') {
        if ($status.$name -ne $true) { "$name is not enabled" }
    }
    if ($null -eq $status.AntivirusSignatureAge -or $status.AntivirusSignatureAge -gt 2) {
        "Signature age missing or stale ($($status.AntivirusSignatureAge) days)"
    }
    foreach ($name in 'DisableArchiveScanning','DisableRealtimeMonitoring','DisableScriptScanning','DisableBehaviorMonitoring','DisableIOAVProtection') {
        if ($prefs.$name -ne $false) { "$name is set or unavailable" }
    }
    if ($prefs.ExclusionPath) { 'Path exclusions still present' }
}

# Only change the disposable GitHub-hosted VM, never a developer PC.
if ($env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted' -and
    $target -eq $env:GITHUB_WORKSPACE) {
    Write-Host "Initial checks: $(Get-ReadinessIssues)"
    $paths = (Get-MpPreference).ExclusionPath
    if ($paths) { Remove-MpPreference -ExclusionPath $paths -ErrorAction Stop }
    Set-MpPreference -DisableRealtimeMonitoring $false -DisableArchiveScanning $false -DisableScriptScanning $false -DisableBehaviorMonitoring $false -DisableIOAVProtection $false -ErrorAction Stop
    for ($attempt = 0; $attempt -lt 15; $attempt++) {
        if (!(Get-ReadinessIssues)) { break }
        Start-Sleep -Seconds 2
    }
}
function Assert-DefenderReady {
    $issues = @(Get-ReadinessIssues)
    if ($issues.Count) { throw "Defender not ready: $($issues -join '; ')" }
    $status = Get-MpComputerStatus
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
