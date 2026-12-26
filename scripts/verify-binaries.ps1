# scripts/verify-binaries.ps1
# Строгая проверка бинарников перед упаковкой на Windows
[CmdletBinding()]
param(
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$Files,
    [int]$MinKb = 50
)

$ErrorActionPreference = "Stop"

if (-not $Files -or $Files.Count -eq 0) {
    Write-Host "::warning::[verify-binaries.ps1] Не указаны файлы для проверки."
    exit 0
}

$minBytes = $MinKb * 1024
$failed = $false

Write-Host "🔍 [verify-binaries.ps1] Проверка $($Files.Count) бинарников (мин. размер: $MinKb КБ / $minBytes байт)..."

foreach ($f in $Files) {
    if (-not (Test-Path $f -PathType Leaf)) {
        Write-Host "::error file=$f::Обязательный бинарник не найден: $f"
        $failed = $true
        continue
    }

    $item = Get-Item $f
    $size = $item.Length
    $sizeKb = [math]::Round($size / 1024, 2)
    $sizeMb = [math]::Round($size / (1024 * 1024), 2)

    if ($size -lt $minBytes) {
        Write-Host "::error file=$f::Бинарник $f подозрительно мал или повреждён: $size байт ($sizeKb КБ). Ожидалось не менее $MinKb КБ ($minBytes байт)!"
        $failed = $true
        continue
    }

    Write-Host "  ✅ $f — OK ($sizeMb МБ / $size байт)"
}

if ($failed) {
    Write-Host "::error::[verify-binaries.ps1] Сборка остановлена: обнаружены отсутствующие или битые бинарники!"
    exit 1
}

Write-Host "✨ [verify-binaries.ps1] Все бинарники успешно прошли валидацию."
