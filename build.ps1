param([ValidateSet('build','run','stop','test')][string]$Action='build')
$ErrorActionPreference='Stop'
Set-Location -LiteralPath $PSScriptRoot
$env:Path="$HOME\.cargo\bin;$env:Path"
$env:CARGO_HOME=Join-Path $PSScriptRoot '.cargo-home'
$env:TEMP=$env:TMP=Join-Path $PSScriptRoot '.tmp'
New-Item -ItemType Directory -Path $env:TEMP -Force | Out-Null
$exe=Join-Path $PSScriptRoot 'NrDesk.exe'
if ($Action -eq 'stop') {
    if (Test-Path $exe) { Start-Process -FilePath $exe -ArgumentList '--quit' -Wait -WindowStyle Hidden }
    return
}
if ($Action -eq 'test') {
    cargo test --release --locked
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    cargo clippy --release --locked -- -D warnings
    exit $LASTEXITCODE
}
cargo build --release --locked
if ($LASTEXITCODE) { exit $LASTEXITCODE }
if (Get-Process -Name NrDesk -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }) {
    Start-Process -FilePath $exe -ArgumentList '--quit' -Wait -WindowStyle Hidden
    Get-Process -Name NrDesk -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe } | Wait-Process -Timeout 5
}
Copy-Item -LiteralPath 'target\release\nrdesk.exe' -Destination $exe -Force
if ($Action -eq 'run') { Start-Process -FilePath $exe -WindowStyle Hidden }
