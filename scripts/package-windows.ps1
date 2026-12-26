# scripts/package-windows.ps1
# Сборка и упаковка портативной версии для Windows x64
[CmdletBinding()]
param(
    [string]$ExePath = "src-tauri/target/x86_64-pc-windows-msvc/release/huawei_e173_studio_tauri.exe",
    [string]$DistDir = "dist-portable",
    [string]$UploadDir = "dist-upload",
    [string]$ZipName = "HuaweiE173Studio-Windows-x64-Portable.zip",
    [string]$OutputExeName = "HuaweiE173Studio.exe"
)

$ErrorActionPreference = "Stop"
$root = (Get-Location).Path
Write-Host "[package-windows.ps1] Рабочий каталог: $root"

# 1. Поиск собранного исполняемого файла (основной + резервные пути)
$candidates = @(
    (Join-Path $root $ExePath),
    (Join-Path $root "src-tauri/target/release/huawei_e173_studio_tauri.exe"),
    (Join-Path $root "target/x86_64-pc-windows-msvc/release/huawei_e173_studio_tauri.exe")
)

$resolvedExe = $null
foreach ($c in $candidates) {
    if (Test-Path -LiteralPath $c -PathType Leaf) {
        $resolvedExe = $c
        break
    }
}

if (-not $resolvedExe) {
    Write-Host "::warning::Бинарник не найден по стандартным путям, выполняю поиск *.exe в src-tauri/target..."
    if (Test-Path (Join-Path $root "src-tauri/target")) {
        Get-ChildItem -Path (Join-Path $root "src-tauri/target") -Filter "*.exe" -Recurse | ForEach-Object {
            Write-Host "  found exe: $($_.FullName) ($($_.Length) bytes)"
        }
    }
    throw "Не найден собранный бинарник huawei_e173_studio_tauri.exe!"
}

Write-Host "[package-windows.ps1] Найден бинарник: $resolvedExe"

# 2. Строгая проверка входного бинарника (мин. 500 КБ)
& "$PSScriptRoot/verify-binaries.ps1" -Files @($resolvedExe) -MinKb 500

# 3. Подготовка каталогов дистрибутива и выгрузки
$distRoot = Join-Path $root $DistDir
$portableFolder = Join-Path $distRoot "HuaweiE173Studio-Windows-x64-Portable"
$uploadRoot = Join-Path $root $UploadDir

if (Test-Path -LiteralPath $distRoot) { Remove-Item -Recurse -Force -LiteralPath $distRoot }
if (Test-Path -LiteralPath $uploadRoot) { Remove-Item -Recurse -Force -LiteralPath $uploadRoot }
New-Item -ItemType Directory -Force -Path $portableFolder | Out-Null
New-Item -ItemType Directory -Force -Path $uploadRoot | Out-Null

# 4. Копирование основного исполняемого файла
$destExe = Join-Path $portableFolder $OutputExeName
Copy-Item -LiteralPath $resolvedExe -Destination $destExe -Force

$altExe = Join-Path $portableFolder "HuaweiE173Studio-Tauri.exe"
Copy-Item -LiteralPath $resolvedExe -Destination $altExe -Force

# 5. Копирование документации и лицензии
foreach ($doc in @("README.md", "CHANGELOG.md", "LICENSE")) {
    $docPath = Join-Path $root $doc
    if (Test-Path -LiteralPath $docPath -PathType Leaf) {
        Copy-Item -LiteralPath $docPath -Destination $portableFolder -Force
    }
}

# 6. Копирование сайдкаров / внешних утилит, если они присутствуют
$sidecarsDir = Join-Path $root "src-tauri/binaries"
if (Test-Path -LiteralPath $sidecarsDir) {
    Get-ChildItem -Path $sidecarsDir -Filter "*.exe" | ForEach-Object {
        Copy-Item -LiteralPath $_.FullName -Destination $portableFolder -Force
        Write-Host "  Добавлен сайдкар: $($_.Name)"
    }
}

# 7. Создание портативного ZIP-архива
$zipDest = Join-Path $root $ZipName
if (Test-Path -LiteralPath $zipDest) { Remove-Item -Force -LiteralPath $zipDest }
Compress-Archive -Path (Join-Path $portableFolder "*") -DestinationPath $zipDest -Force

# 8. Проверка целостности созданного ZIP-архива (мин. 300 КБ)
& "$PSScriptRoot/verify-binaries.ps1" -Files @($zipDest) -MinKb 300

# 9. Генерация SHA-256 контрольных сумм и подготовка плоской папки для upload-artifact
$hashExe = (Get-FileHash -LiteralPath $destExe -Algorithm SHA256).Hash.ToLower()
$hashZip = (Get-FileHash -LiteralPath $zipDest -Algorithm SHA256).Hash.ToLower()

$checksumLines = @(
    "$hashExe  $OutputExeName",
    "$hashExe  HuaweiE173Studio-Tauri.exe",
    "$hashZip  $ZipName"
)

$checksumFile = Join-Path $root "checksums-windows.txt"
$checksumLines | Set-Content -Path $checksumFile -Encoding ascii

Copy-Item -LiteralPath $zipDest -Destination (Join-Path $uploadRoot $ZipName) -Force
Copy-Item -LiteralPath $destExe -Destination (Join-Path $uploadRoot $OutputExeName) -Force
Copy-Item -LiteralPath $checksumFile -Destination (Join-Path $uploadRoot "checksums-windows.txt") -Force

Write-Host "[package-windows.ps1] Содержимое ${uploadRoot}:"
Get-ChildItem -Path $uploadRoot | ForEach-Object {
    Write-Host "  -> $($_.Name) ($($_.Length) bytes)"
}
