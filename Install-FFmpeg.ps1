# Optional local decoder for NrDesk. Run as your normal Windows account.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$tools = Join-Path $PSScriptRoot 'tools'
$destination = Join-Path $tools 'ffmpeg.exe'
if (Test-Path -LiteralPath $destination) { throw 'tools/ffmpeg.exe already exists. Move it aside before installing.' }
[void][IO.Directory]::CreateDirectory($tools)
if ((Get-Item -LiteralPath $tools -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
    throw 'Use a regular tools folder.'
}
$source = 'https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip'
$expected = 'b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd'
$archive = Join-Path $tools ([IO.Path]::GetRandomFileName())
$partial = Join-Path $tools ([IO.Path]::GetRandomFileName())
Add-Type -AssemblyName System.IO.Compression.FileSystem
try {
    Write-Output 'Downloading the FFmpeg 9.1 essentials build from GyanD on GitHub...'
    Invoke-WebRequest -Uri $source -OutFile $archive -UseBasicParsing
    if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $expected) {
        throw 'FFmpeg checksum mismatch. No executable installed.'
    }
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    try {
        $entry = $zip.GetEntry('ffmpeg-9.1-essentials_build/bin/ffmpeg.exe')
        if (!$entry) { throw 'Unexpected FFmpeg archive structure.' }
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $partial, $false)
    } finally { $zip.Dispose() }
    [IO.File]::Move($partial, $destination)
    Write-Output 'FFmpeg installed for this copy of NrDesk.'
} finally {
    foreach ($file in $archive, $partial) {
        if ([IO.File]::Exists($file)) { [IO.File]::Delete($file) }
    }
}
