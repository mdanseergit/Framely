param(
  [switch]$VoskOnly,
  [switch]$WithYolo
)

$ErrorActionPreference = "Stop"
$RootDir = Split-Path -Parent $PSScriptRoot
$BackendDir = Join-Path $RootDir "backend"
$ModelsDir = Join-Path $BackendDir "models"
$ReframeDir = Join-Path $BackendDir "novaclip_reframe"

$VoskVersion = "0.3.45"
$VoskWinSha256 = "F1DCC9CCA460630F81EA8F71794F69C80BED6556D2A4E6237B5785E1D2DFF34B"
$VoskModelSha256 = "30F26242C4EB449F948E42CB302DD7A686CB29A3423A8367F99FF41780942498"
$YoloSha256 = "55ED65C56C91713D23E8402371C6C49A6FD84F257F7DCE452E8D70E41DCBE152"

function Assert-Sha256($ExpectedHash, $FilePath) {
  $actual = (Get-FileHash -Path $FilePath -Algorithm SHA256).Hash
  if ($actual.ToUpperInvariant() -ne $ExpectedHash.ToUpperInvariant()) {
    throw "SHA-256 mismatch for ${FilePath}: expected $ExpectedHash, got $actual"
  }
}

New-Item -ItemType Directory -Force -Path $ModelsDir | Out-Null

$voskWinDir = Join-Path $ModelsDir "vosk-win64-$VoskVersion"
if (-not (Test-Path $voskWinDir)) {
  Write-Host "[fetch-tools] Downloading Vosk Windows $VoskVersion (Apache-2.0)..."
  $tmpZip = Join-Path $env:TEMP "vosk-win64-$VoskVersion.zip"
  curl.exe -fsSL "https://github.com/alphacep/vosk-api/releases/download/v$VoskVersion/vosk-win64-$VoskVersion.zip" -o $tmpZip
  Assert-Sha256 $VoskWinSha256 $tmpZip
  Expand-Archive -Path $tmpZip -DestinationPath $ModelsDir -Force
  Remove-Item $tmpZip -Force
}

if ($VoskOnly) {
  Write-Host "[fetch-tools] -VoskOnly complete."
  exit 0
}

$voskModelDir = Join-Path $ModelsDir "vosk-model-small-en-us-0.15"
if (-not (Test-Path $voskModelDir)) {
  Write-Host "[fetch-tools] Downloading Vosk small English model (Apache-2.0)..."
  $tmpModel = Join-Path $env:TEMP "vosk-model-small-en-us-0.15.zip"
  curl.exe -fsSL "https://alphacephei.com/vosk/models/vosk-model-small-en-us-0.15.zip" -o $tmpModel
  Assert-Sha256 $VoskModelSha256 $tmpModel
  Expand-Archive -Path $tmpModel -DestinationPath $ModelsDir -Force
  Remove-Item $tmpModel -Force
}

Write-Host "[fetch-tools] Downloading yt-dlp.exe (Unlicense) and verifying SHA-256..."
$ytDest = Join-Path $BackendDir "yt-dlp.exe"
curl.exe -fsSL "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe" -o $ytDest
$sumsText = curl.exe -fsSL "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS"
$ytLine = ($sumsText -split "`n" | Where-Object { $_ -match '\syt-dlp\.exe$' } | Select-Object -First 1)
if (-not $ytLine) { throw "Could not locate yt-dlp.exe checksum in SHA2-256SUMS" }
$ytExpected = ($ytLine -split '\s+')[0].Trim()
Assert-Sha256 $ytExpected $ytDest

$venvPy = Join-Path $BackendDir ".venv-stt\Scripts\python.exe"
if (Test-Path $venvPy) {
  Write-Host "[fetch-tools] Ensuring faster-whisper base model is cached in ~/.framely/models..."
  $cacheDir = Join-Path $env:USERPROFILE ".framely\models"
  New-Item -ItemType Directory -Force -Path $cacheDir | Out-Null
  & $venvPy -c "from faster_whisper import WhisperModel; WhisperModel('base', device='cpu', compute_type='int8', download_root=r'$cacheDir')"
}

if ($WithYolo) {
  Write-Host "========================================================================" -ForegroundColor Yellow
  Write-Host "LICENSE NOTICE: Ultralytics YOLO11n-seg weights (yolo11n-seg.pt) are" -ForegroundColor Yellow
  Write-Host "licensed under AGPL-3.0. They are NOT bundled with Framely." -ForegroundColor Yellow
  Write-Host "Review https://github.com/ultralytics/ultralytics/blob/main/LICENSE" -ForegroundColor Yellow
  Write-Host "========================================================================" -ForegroundColor Yellow
  $yoloDest = Join-Path $ReframeDir "yolo11n-seg.pt"
  curl.exe -fsSL "https://github.com/ultralytics/assets/releases/download/v8.3.0/yolo11n-seg.pt" -o $yoloDest
  Assert-Sha256 $YoloSha256 $yoloDest
}

Write-Host "[fetch-tools] Complete."
