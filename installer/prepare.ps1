$ErrorActionPreference = 'Stop'
$toolchain = '1.101.0-x86_64-pc-windows-msvc'
rustup toolchain install $toolchain --profile minimal
if ($LASTEXITCODE) { throw 'Rust installation failed' }
"RUSTUP_TOOLCHAIN=$toolchain" | Out-File $env:GITHUB_ENV -Append -Encoding utf8
# Locate the Windows SDK resource compiler needed by build.rs.
$rc = Get-ChildItem "${env:ProgramFiles(x86)}/Windows Kits/10/bin/10.*/x64/rc.exe" |
    Sort-Object FullName -Descending | Select-Object -First 1
if (!$rc) { throw 'Windows SDK missing' }
$rc.DirectoryName | Out-File $env:GITHUB_PATH -Append -Encoding utf8
$archive = Join-Path $env:RUNNER_TEMP 'upstream.zip'
$payload = New-Item -ItemType Directory -Path "$env:RUNNER_TEMP/payload"
Invoke-WebRequest -UseBasicParsing -Uri 'https://github.com/NoXqc/VesperTV/releases/download/1.0.77/VesperTV-windows-x64.zip' -OutFile $archive
if ((Get-FileHash $archive).Hash -ne '35de3988f5d0bd46f95e8c85dbccdfdb0c4480ad1aa59b9a6a4fa11a0b3c2b0f') {
    throw 'Upstream release archive mismatch'
}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($archive)
$dll = Join-Path $payload.FullName 'libmpv-2.dll'
try {
    [IO.Compression.ZipFileExtensions]::ExtractToFile($zip.GetEntry('libmpv-2.dll'), $dll)
} finally { $zip.Dispose() }
if ((Get-FileHash $dll).Hash -ne 'D5F0694B08C124E785D858D00082F3E3B158DD9138BFC48C0382BF1EB443A5FC') {
    throw 'Playback library mismatch'
}
Copy-Item LICENSE,README.md -Destination $payload.FullName
