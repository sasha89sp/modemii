#!/usr/bin/env bash
# scripts/sign-android-apk.sh
# Выравнивание (zipalign) и подпись (apksigner) APK для Android
# Поддерживает продакшн-ключ через секреты CI или генерацию временного отладочного ключа.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
INPUT_APK="${1:-}"
OUTPUT_APK="${2:-}"

if [[ -z "$INPUT_APK" || -z "$OUTPUT_APK" ]]; then
  echo "Использование: $0 <входной_apk> <выходной_apk>"
  exit 1
fi

if [[ ! -f "$INPUT_APK" ]]; then
  echo "::error::Входной APK не найден: $INPUT_APK"
  exit 1
fi

# Поиск инструментов Android SDK build-tools
ANDROID_BUILD_TOOLS=""
if [[ -n "${ANDROID_HOME:-}" && -d "${ANDROID_HOME}/build-tools" ]]; then
  LATEST_BT=$(ls -1d "${ANDROID_HOME}/build-tools/"* 2>/dev/null | sort -V | tail -n 1 || true)
  if [[ -n "$LATEST_BT" && -d "$LATEST_BT" ]]; then
    ANDROID_BUILD_TOOLS="$LATEST_BT"
  fi
fi

ZIPALIGN="zipalign"
APKSIGNER="apksigner"
if [[ -n "$ANDROID_BUILD_TOOLS" ]]; then
  if [[ -x "${ANDROID_BUILD_TOOLS}/zipalign" ]]; then
    ZIPALIGN="${ANDROID_BUILD_TOOLS}/zipalign"
  fi
  if [[ -x "${ANDROID_BUILD_TOOLS}/apksigner" ]]; then
    APKSIGNER="${ANDROID_BUILD_TOOLS}/apksigner"
  fi
fi

echo "🔐 [sign-android-apk] Подготовка к подписи APK: ${INPUT_APK} -> ${OUTPUT_APK}..."

TEMP_DIR=$(mktemp -d)
trap 'rm -rf "$TEMP_DIR"' EXIT

ALIGNED_APK="${TEMP_DIR}/aligned.apk"
KEYSTORE_FILE="${TEMP_DIR}/release.keystore"
KEY_ALIAS="${ANDROID_KEY_ALIAS:-androiddebugkey}"
KEY_PASS="${ANDROID_KEY_PASSWORD:-android}"
STORE_PASS="${ANDROID_KEYSTORE_PASSWORD:-android}"

# Определение типа ключа подписи
if [[ -n "${ANDROID_KEYSTORE_BASE64:-}" ]]; then
  echo "  🔑 Использование секретного производственного ключа из ANDROID_KEYSTORE_BASE64..."
  echo "$ANDROID_KEYSTORE_BASE64" | base64 -d > "$KEYSTORE_FILE"
elif [[ -n "${ANDROID_KEYSTORE_FILE:-}" && -f "${ANDROID_KEYSTORE_FILE}" ]]; then
  echo "  🔑 Использование keystore из пути ${ANDROID_KEYSTORE_FILE}..."
  cp -f "${ANDROID_KEYSTORE_FILE}" "$KEYSTORE_FILE"
else
  echo "::warning::Секрет ANDROID_KEYSTORE_BASE64 не задан. Генерируется временный отладочный ключ..."
  keytool -genkeypair -v \
    -keystore "$KEYSTORE_FILE" \
    -alias "$KEY_ALIAS" \
    -keypass "$KEY_PASS" \
    -storepass "$STORE_PASS" \
    -keyalg RSA -keysize 2048 -validity 10000 \
    -dname "CN=Huawei E173 Studio Debug, OU=CI, O=HuaweiE173Studio, C=RU" >/dev/null 2>&1
  echo "  ⚠️ ВНИМАНИЕ: APK подписан временным Debug-ключом для CI/CD тестирования!"
fi

# 1. Выравнивание 4-байтными границами (zipalign)
echo "  📐 Выравнивание архива (zipalign 4 байта)..."
"$ZIPALIGN" -f -p 4 "$INPUT_APK" "$ALIGNED_APK"

# 2. Подпись через apksigner (схема v2 + v3)
echo "  ✍️ Подпись APK (apksigner v2/v3)..."
"$APKSIGNER" sign \
  --ks "$KEYSTORE_FILE" \
  --ks-key-alias "$KEY_ALIAS" \
  --ks-pass "pass:${STORE_PASS}" \
  --key-pass "pass:${KEY_PASS}" \
  --out "$OUTPUT_APK" \
  "$ALIGNED_APK"

# 3. Верификация подписи
echo "  🔎 Проверка подписи apksigner verify..."
"$APKSIGNER" verify --verbose "$OUTPUT_APK"

# 4. Проверка размера итогового APK через verify-binaries.sh
bash "${SCRIPT_DIR}/verify-binaries.sh" --min-kb 500 "$OUTPUT_APK"

echo "✨ [sign-android-apk] APK успешно выровнен, подписан и проверен: ${OUTPUT_APK}"
