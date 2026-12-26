#!/usr/bin/env bash
# scripts/generate-checksums.sh
# Генерация единого checksums.txt (SHA-256) и Markdown-таблицы в $GITHUB_STEP_SUMMARY
set -euo pipefail

TARGET_DIR="${1:-.}"
OUTPUT_FILE="${TARGET_DIR}/checksums.txt"
ALT_OUTPUT_FILE="${TARGET_DIR}/SHA256SUMS.txt"

echo "📊 [generate-checksums] Сканирование артефактов в ${TARGET_DIR}..."

EXTENSIONS=("*.zip" "*.exe" "*.apk" "*.aab" "*.dmg" "*.AppImage" "*.deb" "*.tar.gz")
FOUND_FILES=()

for ext in "${EXTENSIONS[@]}"; do
  while IFS= read -r -d '' f; do
    fname="$(basename "$f")"
    # Исключаем промежуточные и временные файлы
    if [[ "$fname" != "unaligned"* && "$fname" != *"temp"* && "$fname" != *"unsigned"* ]]; then
      FOUND_FILES+=("$f")
    fi
  done < <(find "$TARGET_DIR" -maxdepth 3 -type f -name "$ext" -print0 2>/dev/null || true)
done

if [[ ${#FOUND_FILES[@]} -eq 0 ]]; then
  echo "::warning::Артефакты для подсчёта контрольных сумм не найдены в ${TARGET_DIR}."
  exit 0
fi

# Дедупликация списка файлов
mapfile -t UNIQUE_FILES < <(printf "%s\n" "${FOUND_FILES[@]}" | sort -u)

echo "  Найдено ${#UNIQUE_FILES[@]} артефакт(ов)."

CHECKSUM_LINES=()
MD_ROWS=()

for file_path in "${UNIQUE_FILES[@]}"; do
  fname="$(basename "$file_path")"

  # Вычисление SHA-256
  if command -v sha256sum >/dev/null 2>&1; then
    hash_val=$(sha256sum "$file_path" | awk '{print $1}')
  elif command -v shasum >/dev/null 2>&1; then
    hash_val=$(shasum -a 256 "$file_path" | awk '{print $1}')
  else
    hash_val=$(openssl dgst -sha256 "$file_path" | awk '{print $NF}')
  fi

  CHECKSUM_LINES+=("${hash_val}  ${fname}")

  # Определение размера
  if stat -c%s "$file_path" >/dev/null 2>&1; then
    bytes=$(stat -c%s "$file_path")
  else
    bytes=$(stat -f%z "$file_path" 2>/dev/null || wc -c < "$file_path")
  fi

  size_mb=$(awk "BEGIN {printf \"%.2f MB\", ${bytes}/1048576}")

  # Определение платформы по расширению/имени
  platform="Общий"
  case "$fname" in
    *.exe|*Windows*|*.zip) platform="🪟 Windows x64" ;;
    *.apk|*.aab|*Android*) platform="🤖 Android" ;;
    *.AppImage|*.deb|*Linux*) platform="🐧 Linux x64" ;;
    *.dmg|*macOS*|*Darwin*) platform="🍎 macOS" ;;
  esac

  hash_short="${hash_val:0:12}..."
  MD_ROWS+=("| ${platform} | \`${fname}\` | ${size_mb} (${bytes} B) | \`${hash_short}\` | ✅ Готово |")
done

# Запись единого файла контрольных сумм
printf "%s\n" "${CHECKSUM_LINES[@]}" > "$OUTPUT_FILE"
cp -f "$OUTPUT_FILE" "$ALT_OUTPUT_FILE"

echo "✅ Создан файл контрольных сумм: ${OUTPUT_FILE} (${#CHECKSUM_LINES[@]} записей):"
cat "$OUTPUT_FILE"

# Генерация отчёта в GITHUB_STEP_SUMMARY
if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  {
    echo "## 📦 Сводный отчёт сборки артефактов Huawei E173 Studio"
    echo ""
    echo "**Коммит:** \`${GITHUB_SHA:-unknown}\` | **Ветка:** \`${GITHUB_REF_NAME:-unknown}\` | **Запуск:** #${GITHUB_RUN_NUMBER:-1}"
    echo ""
    echo "| Платформа | Артефакт | Размер | SHA-256 (префикс) | Статус |"
    echo "| :--- | :--- | :--- | :--- | :--- |"
    for row in "${MD_ROWS[@]}"; do
      echo "$row"
    done
    echo ""
    echo "> 🔐 Полный список хэшей сохранён в файле \`checksums.txt\` в составе релиза."
  } >> "$GITHUB_STEP_SUMMARY"
  echo "📋 Отчёт успешно добавлен в GITHUB_STEP_SUMMARY."
fi
