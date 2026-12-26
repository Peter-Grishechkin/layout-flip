#!/bin/sh
# Установка и обновление Layout Flip:
#   curl -fsSL https://raw.githubusercontent.com/Peter-Grishechkin/layout-flip/main/install.sh | sh
# Папку можно задать самому: ... | LAYOUT_FLIP_DIR="$HOME/Applications" sh
set -eu

main() {
    from="https://github.com/Peter-Grishechkin/layout-flip/releases/latest/download"
    if [ "$(uname -s)" != Darwin ] || [ "$(uname -m)" != arm64 ]; then
        echo "Нужен Mac с процессором Apple (M1 и новее)." >&2; exit 1
    fi
    dir=${LAYOUT_FLIP_DIR:-/Applications}
    if [ ! -w "$dir" ] && [ -z "${LAYOUT_FLIP_DIR:-}" ]; then dir="$HOME/Applications"; fi
    mkdir -p "$dir"
    app="$dir/Layout Flip.app"
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT

    echo "Скачиваю Layout Flip..."
    curl -fsSL -o "$tmp/Layout-Flip.zip" "$from/Layout-Flip.zip"
    curl -fsSL -o "$tmp/Layout-Flip.zip.sha256" "$from/Layout-Flip.zip.sha256"
    (cd "$tmp" && shasum -a 256 -c Layout-Flip.zip.sha256 >/dev/null) || { echo "Файл скачался с ошибкой, запустите команду ещё раз." >&2; exit 1; }
    ditto -x -k "$tmp/Layout-Flip.zip" "$tmp/new"
    codesign --verify --strict "$tmp/new/Layout Flip.app"

    # прежняя версия: закрыть и заменить; настройки лежат отдельно и остаются
    pkill -x layout-switcher 2>/dev/null && sleep 1 || true
    rm -rf "$app"
    ditto "$tmp/new/Layout Flip.app" "$app"
    # разрешение от прежней версии к новой не подходит, хотя переключатель выглядит включённым
    tccutil reset Accessibility local.layout-flip >/dev/null 2>&1 || true
    open "$app" --args --ask-access

    echo "Готово: $app"
    echo
    echo "Остался один шаг, его macOS разрешает только вручную:"
    echo "включите Layout Flip в открывшемся окне «Универсальный доступ»."
    echo "Окно Layout Flip станет красным – значит, работает."
}
main
