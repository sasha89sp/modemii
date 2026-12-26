#!/usr/bin/env bash
# scripts/prepare-android-assets.sh
# Подготовка Android-проекта к обходу ограничений W^X:
# 1. Создаёт директории jniLibs для архитектур arm64-v8a, armeabi-v7a, x86_64.
# 2. Переименовывает вспомогательные бинарники в формат lib<name>.so.
# 3. Настраивает Gradle: packaging.jniLibs.useLegacyPackaging = true,
#    что заставляет Android распаковывать .so в системный каталог lib/ с правами на исполнение (+x).
set -euo pipefail

ANDROID_APP_DIR="src-tauri/gen/android/app"
JNILIBS_DIR="${ANDROID_APP_DIR}/src/main/jniLibs"
ARCHS=("arm64-v8a" "armeabi-v7a" "x86_64")

echo "🤖 [prepare-android-assets] Настройка структуры jniLibs для обхода ограничений Android W^X..."

# 1. Создание каталогов jniLibs для поддерживаемых архитектур
for arch in "${ARCHS[@]}"; do
  target_dir="${JNILIBS_DIR}/${arch}"
  mkdir -p "$target_dir"
  echo "  📁 Проверена директория: ${target_dir}"
done

# 2. Поиск и упаковка сайдкаров / утилит в виде библиотек lib*.so
SIDECARS_SRC="src-tauri/binaries"
if [[ -d "$SIDECARS_SRC" ]]; then
  echo "  🔍 Поиск вспомогательных бинарников в ${SIDECARS_SRC}..."
  for arch in "${ARCHS[@]}"; do
    arch_src="${SIDECARS_SRC}/${arch}"
    if [[ -d "$arch_src" ]]; then
      for bin in "$arch_src"/*; do
        if [[ -f "$bin" ]]; then
          bin_name="$(basename "$bin")"
          # Если имя не начинается с lib, добавляем префикс lib и суффикс .so
          if [[ "$bin_name" != lib*.so ]]; then
            so_name="lib${bin_name%.*}.so"
          else
            so_name="$bin_name"
          fi
          dest="${JNILIBS_DIR}/${arch}/${so_name}"
          cp -f "$bin" "$dest"
          chmod 755 "$dest"
          echo "    ✅ Сайдкар ${bin_name} упакован как ${so_name} в ${arch}"
        fi
      done
    fi
  done
fi

# 3. Проверка и патчинг build.gradle(.kts) на useLegacyPackaging = true
GRADLE_KTS="${ANDROID_APP_DIR}/build.gradle.kts"
GRADLE_GROOVY="${ANDROID_APP_DIR}/build.gradle"

patch_gradle() {
  local file="$1"
  if [[ -f "$file" ]]; then
    if grep -q "useLegacyPackaging" "$file"; then
      echo "  ✅ Флаг useLegacyPackaging уже включён в ${file}"
    else
      echo "  📝 Добавление useLegacyPackaging = true в ${file}..."
      # Добавляем packaging блок
      if [[ "$file" == *.kts ]]; then
        cat << 'EOF' >> "$file"

// Добавлено скриптом сборки для обхода Android W^X (распаковка .so в data/app/.../lib)
android {
    packaging {
        jniLibs {
            useLegacyPackaging = true
        }
    }
}
EOF
      else
        cat << 'EOF' >> "$file"

// Добавлено скриптом сборки для обхода Android W^X (распаковка .so в data/app/.../lib)
android {
    packagingOptions {
        jniLibs {
            useLegacyPackaging = true
        }
    }
}
EOF
      fi
      echo "  ✅ Конфигурация packaging успешно обновлена."
    fi
  fi
}

patch_gradle "$GRADLE_KTS"
patch_gradle "$GRADLE_GROOVY"

echo "✨ [prepare-android-assets] Подготовка Android завершена."
