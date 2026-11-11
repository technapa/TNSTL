$ErrorActionPreference = "Stop"

$ProjectDir = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $ProjectDir

$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"

Write-Host "==> [1/4] Arrêt de toute instance TNSTL en cours..." -ForegroundColor Cyan
Get-Process TNSTL -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

Write-Host "==> [2/4] Compilation du frontend TypeScript / Vite..." -ForegroundColor Cyan
& npm.cmd run build
if ($LASTEXITCODE -ne 0) {
    throw "Échec de la compilation frontend (npm run build)."
}

Write-Host "==> [3/4] Compilation native Rust + Tauri (Release Windows .exe)..." -ForegroundColor Cyan
& cargo.exe build --manifest-path "$ProjectDir\src-tauri\Cargo.toml" --release
if ($LASTEXITCODE -ne 0) {
    throw "Échec de la compilation Rust (cargo build --release)."
}

$BuiltExe = Join-Path $ProjectDir "src-tauri\target\release\TNSTL.exe"
if (-not (Test-Path $BuiltExe)) {
    throw "Binaire introuvable : $BuiltExe"
}

Write-Host "==> [4/4] Publication immédiate dans C:\App\TNSTL\TNSTL.exe..." -ForegroundColor Cyan
$PublishDir = "C:\App\TNSTL"
New-Item -ItemType Directory -Force -Path $PublishDir | Out-Null
$PublishedExe = Join-Path $PublishDir "TNSTL.exe"
Copy-Item -Path $BuiltExe -Destination $PublishedExe -Force

$SrcHash = (Get-FileHash -Path $BuiltExe -Algorithm SHA256).Hash
$DstHash = (Get-FileHash -Path $PublishedExe -Algorithm SHA256).Hash
if ($SrcHash -ne $DstHash) {
    throw "Discordance de hash SHA-256 lors de la publication!"
}

$SizeMB = [Math]::Round((Get-Item $PublishedExe).Length / 1MB, 2)
Write-Host "SUCCÈS : $PublishedExe publié ($SizeMB Mo, SHA-256: $DstHash)" -ForegroundColor Green
