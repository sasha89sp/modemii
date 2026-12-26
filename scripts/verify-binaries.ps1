# scripts/verify-binaries.ps1
# Строгая проверка бинарников перед упаковкой на Windows
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string[]]$Files,
    [int]$MinKb = 50
)

$ErrorActionPreference = "Stop"

if (-not $Files -or $Files.Count -eq 0) {
    throw "[verify-binaries.ps1] Не указаны файлы для проверки."
}

$minBytes = $MinKb * 1024
$errors = @()

Write-Host "[verify-binaries.ps1] Проверка $($Files.Count) файл(ов) (мин. размер: $MinKb КБ / $minBytes байт)..."

foreach ($f in $Files) {
    if (-not (Test-Path -LiteralPath $f -PathType Leaf)) {
        $msg = "Обязательный файл не найден: $f"
        Write-Host "::error file=$f::$msg"
        $errors += $msg
        continue
    }

    $item = Get-Item -LiteralPath $f
    $size = $item.Length
    $sizeKb = [math]::Round($size / 1024, 2)
    $sizeMb = [math]::Round($size / (1024 * 1024), 2)

    if ($size -lt $minBytes) {
        $msg = "Файл $f подозрительно мал или повреждён: $size байт ($sizeKb КБ). Ожидалось не менее $MinKb КБ ($minBytes байт)!"
        Write-Host "::error file=$f::$msg"
        $errors += $msg
        continue
    }

    Write-Host "  OK: $f ($sizeMb MB / $size bytes)"
}

if ($errors.Count -gt 0) {
    throw "[verify-binaries.ps1] Сборка остановлена: $($errors -join '; ')"
}

Write-Host "[verify-binaries.ps1] Все файлы успешно прошли валидацию."
