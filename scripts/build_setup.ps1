param(
    [string]$OutExe = "",
    [switch]$SkipNpmCi
)

$ErrorActionPreference = "Stop"
$ProjectRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $ProjectRoot

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
}

if (-not $SkipNpmCi) {
    Write-Host "[0/3] Installing production-only bridge Node dependencies (npm ci --omit=dev)..."
    Push-Location (Join-Path $ProjectRoot "bridge\app")
    npm ci --omit=dev
    $npmEc = $LASTEXITCODE
    Pop-Location
    if ($npmEc -ne 0) { exit $npmEc }
}

Write-Host "[1/3] Building tiktok-studio-lite.exe (release)..."
cargo build --release -p tiktok-studio-lite
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[2/3] Packing embedded TTLB installer payload..."
$AppExe = Join-Path $ProjectRoot "target\release\tiktok-studio-lite.exe"
$PayloadPath = Join-Path $ProjectRoot "target\installer_payload.bin"

$Files = New-Object System.Collections.Generic.List[object]
function Add-PayloadFile([string]$AbsPath, [string]$RelPath) {
    if ($RelPath -match '\.(dll|node|ico|asar|pak)$|mediasdk_proto\.json|^\.runtime/|^\.userdata/|__pycache__') {
        throw "Refused forbidden proprietary file in installer payload: $RelPath"
    }
    $Files.Add([pscustomobject]@{ Abs = $AbsPath; Rel = ($RelPath -replace '\\', '/') })
}

Add-PayloadFile $AppExe "tiktok-studio-lite.exe"
foreach ($rootFile in @("README.md", "LICENSE", "NOTICE")) {
    $p = Join-Path $ProjectRoot $rootFile
    if (Test-Path $p) { Add-PayloadFile $p $rootFile }
}
Add-PayloadFile (Join-Path $ProjectRoot "bridge\stage_runtime.ps1") "bridge/stage_runtime.ps1"
Add-PayloadFile (Join-Path $ProjectRoot "bridge\app\bridge.js") "bridge/app/bridge.js"
Add-PayloadFile (Join-Path $ProjectRoot "bridge\app\protocol_core.js") "bridge/app/protocol_core.js"
Add-PayloadFile (Join-Path $ProjectRoot "bridge\app\browser_source_preload.js") "bridge/app/browser_source_preload.js"
foreach ($sub in @("rpc", "protocol", "runtime")) {
    $SubDir = Join-Path $ProjectRoot "bridge\app\$sub"
    if (Test-Path $SubDir) {
        foreach ($f in (Get-ChildItem -Path $SubDir -Recurse -File)) {
            $rel = $f.FullName.Substring($ProjectRoot.Length + 1)
            Add-PayloadFile $f.FullName $rel
        }
    }
}
Add-PayloadFile (Join-Path $ProjectRoot "scripts\extract_mediasdk_proto.js") "scripts/extract_mediasdk_proto.js"

$NodeMods = Join-Path $ProjectRoot "bridge\app\node_modules"
if (Test-Path $NodeMods) {
    foreach ($f in (Get-ChildItem -Path $NodeMods -Recurse -File)) {
        $rel = $f.FullName.Substring($ProjectRoot.Length + 1)
        $normRel = $rel -replace '\\', '/'
        # Pack only runtime JS/JSON files needed by protobufjs; skip docs, sourcemaps, TS types, tests, and .bin shims
        if ($normRel -match '(^|/)\.bin/|/tests?/|/docs?/|/cli/|\.(md|markdown|txt|map|d\.ts|ts|yml|yaml|tgz)$') {
            continue
        }
        Add-PayloadFile $f.FullName $rel
    }
}

# Serialize TTLB raw stream and compress with raw Deflate
$ms = New-Object System.IO.MemoryStream
$bw = New-Object System.IO.BinaryWriter($ms, [System.Text.Encoding]::UTF8, $true)
$bw.Write([byte[]][System.Text.Encoding]::ASCII.GetBytes("TTLB"))
$bw.Write([uint32]$Files.Count)
foreach ($item in $Files) {
    $pathBytes = [System.Text.Encoding]::UTF8.GetBytes($item.Rel)
    $dataBytes = [System.IO.File]::ReadAllBytes($item.Abs)
    $bw.Write([uint32]$pathBytes.Length)
    $bw.Write($pathBytes)
    $bw.Write([uint32]$dataBytes.Length)
    $bw.Write($dataBytes)
}
$bw.Flush()
$rawBytes = $ms.ToArray()
$bw.Dispose()
$ms.Dispose()

$outFs = [System.IO.File]::Create($PayloadPath)
$deflate = New-Object System.IO.Compression.DeflateStream($outFs, [System.IO.Compression.CompressionLevel]::Optimal, $false)
$deflate.Write($rawBytes, 0, $rawBytes.Length)
$deflate.Dispose()

Write-Host ("      Packed {0} files ({1:N2} MB raw -> {2:N2} MB compressed)" -f $Files.Count, ($rawBytes.Length / 1MB), ((Get-Item $PayloadPath).Length / 1MB))

Write-Host "[3/3] Building single-file TikTok-LIVE-Studio-Lite-Setup.exe..."
$env:TTL_INSTALLER_PAYLOAD = $PayloadPath
cargo build --release -p studio-installer
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$BuiltSetup = Join-Path $ProjectRoot "target\release\tiktok-studio-lite-setup.exe"
$FinalSetup = if ([string]::IsNullOrWhiteSpace($OutExe)) {
    Join-Path $ProjectRoot "target\release\TikTok-LIVE-Studio-Lite-Setup.exe"
} else {
    $OutExe
}
Copy-Item -Path $BuiltSetup -Destination $FinalSetup -Force
$fi = Get-Item $FinalSetup
$hash = (Get-FileHash $FinalSetup -Algorithm SHA256).Hash
Write-Host ("DONE: {0} ({1:N2} MB, SHA256={2})" -f $fi.FullName, ($fi.Length / 1MB), $hash)
