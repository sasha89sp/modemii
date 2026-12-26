#!/usr/bin/env bash
# scripts/verify-binaries.sh
# Строгая проверка бинарников перед упаковкой:
# 1. Проверяет физическое наличие файла
# 2. Проверяет минимальный размер (отсекает 0 байт и битые 404 HTML-заглушки)
# 3. Проверяет права на исполнение (на Unix)
set -euo pipefail

MIN_KB=50
FILES=()

while [[ $# -gt 0 ]]; do
  case "$1" in
    --min-kb)
      MIN_KB="$2"
      shift 2
      ;;
    -h|--help)
      echo "Использование: $0 [--min-kb <размер_в_КБ>] <файл1> [файл2 ...]"
      exit 0
      ;;
    *)
      FILES+=("$1")
      shift
      ;;
  esac
done

if [[ ${#FILES[@]} -eq 0 ]]; then
  echo "::warning::[verify-binaries] Не указаны файлы для проверки."
  exit 0
fi

MIN_BYTES=$((MIN_KB * 1024))
FAILED=0

echo "🔍 [verify-binaries] Запуск строгой проверки ${#FILES[@]} бинарник(ов)... (мин. размер: ${MIN_KB} КБ / ${MIN_BYTES} байт)"

for FILE in "${FILES[@]}"; do
  if [[ ! -e "$FILE" ]]; then
    echo "::error file=${FILE}::Обязательный бинарник не найден: ${FILE}"
    FAILED=1
    continue
  fi

  if [[ -d "$FILE" ]]; then
    echo "::error file=${FILE}::Указанный путь является каталогом, а не файлом: ${FILE}"
    FAILED=1
    continue
  fi

  # Определение размера файла
  if stat -c%s "$FILE" >/dev/null 2>&1; then
    SIZE=$(stat -c%s "$FILE")
  else
    SIZE=$(stat -f%z "$FILE" 2>/dev/null || wc -c < "$FILE")
  fi

  SIZE_KB=$((SIZE / 1024))
  SIZE_MB=$(awk "BEGIN {printf \"%.2f\", ${SIZE}/1048576}")

  if [[ $SIZE -lt $MIN_BYTES ]]; then
    echo "::error file=${FILE}::Бинарник ${FILE} подозрительно мал или повреждён: ${SIZE} байт (${SIZE_KB} КБ). Ожидалось не менее ${MIN_KB} КБ (${MIN_BYTES} байт)!"
    FAILED=1
    continue
  fi

  # Проверка прав на исполнение (для Linux / macOS)
  if [[ "$OSTYPE" != "msys"* && "$OSTYPE" != "win32"* && "$OSTYPE" != "cygwin"* ]]; then
    if [[ ! -x "$FILE" && "$FILE" != *.zip && "$FILE" != *.apk && "$FILE" != *.aab && "$FILE" != *.dmg && "$FILE" != *.so ]]; then
      echo "::warning file=${FILE}::Файл ${FILE} не имеет флага исполнения (+x). Назначаем chmod +x..."
      chmod +x "$FILE" || true
    fi
  fi

  echo "  ✅ ${FILE} — OK (${SIZE_MB} МБ / ${SIZE} байт)"
done

if [[ $FAILED -ne 0 ]]; then
  echo "::error::[verify-binaries] Сборка остановлена: обнаружены отсутствующие или битые бинарники!"
  exit 1
fi

echo "✨ [verify-binaries] Все бинарники успешно прошли валидацию."
