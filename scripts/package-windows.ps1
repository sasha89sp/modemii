# scripts/package-windows.ps1
# Сборка и упаковка портативной версии для Windows x64
[CmdletBinding()]
param(
    [string]$ExePath = "src-tauri/target/x86_64-pc-windows-msvc/release/huawei_e173_studio_tauri.exe",
    [string]$DistDir = "dist-portable",
    [string]$ZipName = "HuaweiE173Studio-Windows-x64-Portable.zip",
    [string]$OutputExeName = "HuaweiE173Studio.exe"
)

$ErrorActionPreference = "Stop"

Write-Host "📦 [package-windows.ps1] Начало упаковки Windows Portable..."

# 1. Строгая проверка входного бинарника (мин. 500 КБ)
& "$PSScriptRoot/verify-binaries.ps1" -Files $ExePath -MinKb 500
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# 2. Подготовка каталога дистрибутива
$portableFolder = Join-Path $DistDir "HuaweiE173Studio-Windows-x64-Portable"
if (Test-Path $DistDir) {
    Remove-Item -Recurse -Force $DistDir -ErrorAction SilentlyContinue
}
New-Item -ItemType Directory -Force -Path $portableFolder | Out-Null

# 3. Копирование основного исполняемого файла
$destExe = Join-Path $portableFolder $OutputExeName
Copy-Item $ExePath $destExe -Force
Write-Host "  ✅ Скопирован бинарник: $destExe"

# Также сохраняем альтернативное имя для совместимости
$altExe = Join-Path $portableFolder "HuaweiE173Studio-Tauri.exe"
Copy-Item $ExePath $altExe -Force

# 4. Копирование документации и лицензии
$docFiles = @("README.md", "CHANGELOG.md", "LICENSE")
foreach ($doc in $docFiles) {
    if (Test-Path $doc) {
        Copy-Item $doc $portableFolder -Force
        Write-Host "  ✅ Добавлен файл: $doc"
    }
}

# 5. Копирование сайдкаров / внешних утилит, если они присутствуют
$sidecarsDir = "src-tauri/binaries"
if (Test-Path $sidecarsDir) {
    Get-ChildItem -Path $sidecarsDir -Filter "*.exe" | ForEach-Object {
        Copy-Item $_.FullName $portableFolder -Force
        Write-Host "  ✅ Добавлен сайдкар: $($_.Name)"
    }
}

# 6. Создание портативного ZIP-архива
if (Test-Path $ZipName) {
    Remove-Item -Force $ZipName -ErrorAction SilentlyContinue
}
Write-Host "  🗜️ Создание архива $ZipName..."
Compress-Archive -Path "$portableFolder/*" -DestinationPath $ZipName -Force

# 7. Проверка целостности созданного ZIP-архива (мин. 300 КБ)
& "$PSScriptRoot/verify-binaries.ps1" -Files $ZipName -MinKb 300
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# 8. Генерация SHA-256 контрольных сумм
$hashExe = (Get-FileHash $destExe -Algorithm SHA256).Hash.ToLower()
$hashZip = (Get-FileHash $ZipName -Algorithm SHA256).Hash.ToLower()

$checksumLines = @(
    "$hashExe  $OutputExeName",
    "$hashExe  HuaweiE173Studio-Tauri.exe",
    "$hashZip  $ZipName"
)

$checksumFile = "checksums-windows.txt"
$checksumLines | Set-Content -Path $checksumFile -Encoding ascii
Write-Host "  📝 Контрольные суммы записаны в $checksumFile"
$checksumLines | ForEach-Object { Write-Host "     $_" }

Write-Host "✨ [package-windows.ps1] Упаковка Windows x64 Portable завершена успешно!"
