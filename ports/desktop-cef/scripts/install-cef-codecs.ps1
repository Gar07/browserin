param(
    [string]$CefPath = $(if ($env:CEF_PATH) { $env:CEF_PATH } else { Join-Path $env:LOCALAPPDATA "browserin-cef-cache" }),
    [switch]$Force
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$CefVersion = "158.0.7"
$CefTag = "158.0.7+g8900448+chromium-158.0.8127.108"
$EscTag = [System.Uri]::EscapeDataString($CefTag)

$ArchProc = $env:PROCESSOR_ARCHITECTURE
if ($env:PROCESSOR_ARCHITEW6432) { $ArchProc = $env:PROCESSOR_ARCHITEW6432 }
switch ($ArchProc) {
    "ARM64" {
        $AssetPlatform = "windowsarm64"
        $RustDirName = "cef_windows_aarch64"
    }
    default {
        $AssetPlatform = "windows64"
        $RustDirName = "cef_windows_x86_64"
    }
}

$ArchiveName = "cef_binary_${CefTag}_${AssetPlatform}_minimal.tar.bz2"
$BaseUrl = "https://github.com/anomalyco/cef-builds/releases/download/$EscTag"
$ArchiveUrl = "$BaseUrl/$ArchiveName"
$Sha256Url = "$BaseUrl/$ArchiveName.sha256"

$VersionRoot = Join-Path $CefPath $CefVersion
$TargetDir = Join-Path $VersionRoot $RustDirName
$MarkerFile = Join-Path $TargetDir ".browserin-proprietary-codecs"

if ((Test-Path $MarkerFile) -and (-not $Force)) {
    Write-Host "[OK] CEF proprietary codecs sudah terpasang di: $TargetDir"
    exit 0
}

$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("browserin-cef-codecs-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

try {
    $ArchiveFile = Join-Path $TmpDir $ArchiveName
    $Sha256File = Join-Path $TmpDir "$ArchiveName.sha256"

    Write-Host "[1/4] Mengunduh checksum & arsip CEF ($AssetPlatform, proprietary_codecs=true)..."
    Invoke-WebRequest -Uri $Sha256Url -OutFile $Sha256File -UseBasicParsing
    Invoke-WebRequest -Uri $ArchiveUrl -OutFile $ArchiveFile -UseBasicParsing

    $ExpectedHash = ((Get-Content $Sha256File -Raw).Trim().Split([char[]]" `t`r`n", [StringSplitOptions]::RemoveEmptyEntries)[0]).ToLowerInvariant()
    $ActualHash = (Get-FileHash -Path $ArchiveFile -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($ActualHash -ne $ExpectedHash) {
        throw "Verifikasi SHA256 gagal! expected=$ExpectedHash actual=$ActualHash"
    }
    Write-Host "[2/4] SHA256 terverifikasi ($ActualHash)."

    $ActualSha1 = (Get-FileHash -Path $ArchiveFile -Algorithm SHA1).Hash.ToLowerInvariant()

    Write-Host "[3/4] Mengekstrak arsip CEF..."
    $ExtractRoot = Join-Path $TmpDir "extract"
    New-Item -ItemType Directory -Force -Path $ExtractRoot | Out-Null
    & tar -xjf $ArchiveFile -C $ExtractRoot
    if ($LASTEXITCODE -ne 0) {
        throw "tar gagal mengekstrak $ArchiveFile (exit $LASTEXITCODE)"
    }

    $InnerDir = Join-Path $ExtractRoot ("cef_binary_${CefTag}_${AssetPlatform}_minimal")
    if (-not (Test-Path $InnerDir)) {
        $InnerDir = (Get-ChildItem -Path $ExtractRoot -Directory | Select-Object -First 1).FullName
    }
    if (-not (Test-Path (Join-Path $InnerDir "Release"))) {
        throw "Struktur arsip CEF tidak valid: direktori Release tidak ditemukan di $InnerDir"
    }

    New-Item -ItemType Directory -Force -Path $VersionRoot | Out-Null
    $StageDir = Join-Path $VersionRoot ("stage_" + $RustDirName)
    if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }

    Move-Item -Path (Join-Path $InnerDir "Release") -Destination $StageDir

    $ResDir = Join-Path $InnerDir "Resources"
    if (Test-Path $ResDir) {
        Get-ChildItem -Path $ResDir -Force | ForEach-Object {
            Move-Item -Path $_.FullName -Destination (Join-Path $StageDir $_.Name) -Force
        }
    }

    foreach ($item in @("CMakeLists.txt", "cmake", "include", "libcef_dll", "CREDITS.html")) {
        $src = Join-Path $InnerDir $item
        if (Test-Path $src) {
            Move-Item -Path $src -Destination (Join-Path $StageDir $item) -Force
        }
    }

    $ArchiveJson = @{
        type = "minimal"
        name = $ArchiveName
        sha1 = $ActualSha1
    } | ConvertTo-Json
    [System.IO.File]::WriteAllText((Join-Path $StageDir "archive.json"), $ArchiveJson, (New-Object System.Text.UTF8Encoding($false)))
    [System.IO.File]::WriteAllText((Join-Path $StageDir ".browserin-proprietary-codecs"), "source=$ArchiveUrl`nsha256=$ActualHash`n", (New-Object System.Text.UTF8Encoding($false)))

    Write-Host "[4/4] Memasang ke $TargetDir..."
    $BackupDir = Join-Path $VersionRoot ("old_" + $RustDirName)
    if (Test-Path $BackupDir) { Remove-Item -Recurse -Force $BackupDir }
    if (Test-Path $TargetDir) {
        Move-Item -Path $TargetDir -Destination $BackupDir
    }
    Move-Item -Path $StageDir -Destination $TargetDir
    if (Test-Path $BackupDir) {
        Remove-Item -Recurse -Force $BackupDir -ErrorAction SilentlyContinue
    }

    Write-Host "[SELESAI] CEF dengan proprietary_codecs=true siap digunakan di: $TargetDir"
} finally {
    if (Test-Path $TmpDir) {
        Remove-Item -Recurse -Force $TmpDir -ErrorAction SilentlyContinue
    }
}
