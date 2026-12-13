[CmdletBinding()]
param(
    [switch]$Clean,
    [switch]$Zip,
    [switch]$Deploy,
    [switch]$StopRunning,
    [switch]$Launch,
    [switch]$SkipBuild,
    [string]$DeployPath = "E:\Time"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $Root

$Version = (Get-Content (Join-Path $Root "Cargo.toml") |
    Where-Object { $_ -match '^version\s*=\s*"([^"]+)"' } |
    Select-Object -First 1) -replace '^version\s*=\s*"([^"]+)"$', '$1'
if (-not $Version) { throw "无法从 Cargo.toml 读取版本号" }

if ($Clean) {
    Write-Host "==> cargo clean" -ForegroundColor Cyan
    & cargo clean
    if ($LASTEXITCODE -ne 0) { throw "cargo clean 失败" }
}

if (-not $SkipBuild) {
    Write-Host "==> cargo build --release --locked" -ForegroundColor Cyan
    & cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw "Release 构建失败" }
}

$SourceExe = Join-Path $Root "target\release\Time.exe"
if (-not (Test-Path $SourceExe)) { throw "未找到构建产物：$SourceExe" }

# Verify it is a Windows GUI binary, not a console app.
$bytes = [System.IO.File]::ReadAllBytes($SourceExe)
$peOffset = [BitConverter]::ToInt32($bytes, 0x3C)
$subsystem = [BitConverter]::ToUInt16($bytes, $peOffset + 0x5C)
if ($subsystem -ne 2) { throw "PE Subsystem 不是 Windows GUI（实际 $subsystem）" }

$Publish = Join-Path $Root "publish"
New-Item -ItemType Directory -Force -Path $Publish | Out-Null
$PublishedExe = Join-Path $Publish "Time.exe"
Copy-Item -LiteralPath $SourceExe -Destination $PublishedExe -Force
Copy-Item -LiteralPath (Join-Path $Root "README.md") -Destination $Publish -Force
Copy-Item -LiteralPath (Join-Path $Root "LICENSE") -Destination $Publish -Force

$info = (Get-Item $PublishedExe).VersionInfo
$hash = (Get-FileHash -LiteralPath $PublishedExe -Algorithm SHA256).Hash.ToLowerInvariant()
$sizeKiB = [math]::Round((Get-Item $PublishedExe).Length / 1KB, 1)
$builtAt = (Get-Date).ToString("yyyy-MM-dd HH:mm:ss zzz")

@(
    "$hash  Time.exe"
) | Set-Content -LiteralPath (Join-Path $Publish "SHA256SUMS.txt") -Encoding ASCII

@(
    "Product: $($info.ProductName)"
    "Version: $($info.FileVersion)"
    "File: Time.exe"
    "Size: $sizeKiB KiB"
    "SHA256: $hash"
    "Built: $builtAt"
    "Profile: release, opt-level=z, fat LTO, strip"
) | Set-Content -LiteralPath (Join-Path $Publish "BUILD_INFO.txt") -Encoding UTF8

if ($Zip) {
    $zipPath = Join-Path $Publish "Time-v$Version-win64.zip"
    if (Test-Path $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
    Compress-Archive -Path $PublishedExe, (Join-Path $Publish "README.md"), (Join-Path $Publish "LICENSE") -DestinationPath $zipPath
    Write-Host "==> ZIP: $zipPath" -ForegroundColor Green
}

Write-Host ""
Write-Host "Publish ready" -ForegroundColor Green
Write-Host "  exe    : $PublishedExe"
Write-Host "  size   : $sizeKiB KiB"
Write-Host "  sha256 : $hash"

if ($Deploy) {
    $running = Get-Process -Name "Time" -ErrorAction SilentlyContinue
    if ($running) {
        if (-not $StopRunning) {
            throw "Time 正在运行，无法替换。请退出托盘中的 Time，或使用 -Deploy -StopRunning。"
        }
        Write-Host "==> 停止正在运行的 Time" -ForegroundColor Yellow
        $running | Stop-Process -Force
        Start-Sleep -Milliseconds 350
    }

    New-Item -ItemType Directory -Force -Path $DeployPath | Out-Null
    Copy-Item -LiteralPath $PublishedExe -Destination (Join-Path $DeployPath "Time.exe") -Force
    Copy-Item -LiteralPath (Join-Path $Publish "README.md") -Destination $DeployPath -Force
    Copy-Item -LiteralPath (Join-Path $Publish "LICENSE") -Destination $DeployPath -Force

    Write-Host ""
    Write-Host "Deployed" -ForegroundColor Green
    Write-Host "  folder : $DeployPath"
    Write-Host "  exe    : $(Join-Path $DeployPath 'Time.exe')"
    Write-Host "  开机自启默认关闭；在托盘右键菜单 -> 设置 中开启。" -ForegroundColor DarkGray

    if ($Launch) {
        Write-Host "==> 启动 Time（驻留托盘）" -ForegroundColor Cyan
        & (Join-Path $DeployPath "Time.exe")
    }
}
