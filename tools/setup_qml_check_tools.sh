#!/usr/bin/env bash
# Prepare a self-contained Qt 6 lint toolchain for the Linux x86_64 CI runner.
# KDE packages are extracted for QML type metadata only; no packages are installed.
set -euo pipefail

root="$(mkdir -p -- "$1" && cd -- "$1" && pwd)"
printf '%s\n' 'PySide6-Essentials==6.10.2 --hash=sha256:660aea45bfa36f1e06f799b934c2a7df963bd31abc5083e8bb8a5bfaef45686b' > "$root/requirements.txt"
python3 -m pip install --only-binary=:all: --no-deps --require-hashes --no-cache-dir \
    --target "$root/python" -r "$root/requirements.txt" >&2

while read -r digest package; do
    archive="$root/${package##*/}"
    curl --fail --silent --show-error --location --retry 2 --max-time 90 \
        "https://deb.debian.org/debian/$package" -o "$archive"
    printf '%s  %s\n' "$digest" "$archive" | sha256sum --check --status
    dpkg-deb --extract "$archive" "$root/kde"
    rm -- "$archive"
done <<'KDE_PACKAGES'
b987188e58ce0a5f9b90e8a31fc3256ca50e014437ed62678ecda6ea1d9f28c4 pool/main/k/kf6-kirigami/qml6-module-org-kde-kirigami_6.13.0-2_amd64.deb
8ba64617cce85b220fdc48c826c389fb8ddb812d767e5d73434aa136d47449ba pool/main/k/kirigami-addons/qml6-module-org-kde-kirigamiaddons-components_1.7.0-1_amd64.deb
a64cbc861a9181f06979c5b1d841ea069775ca803b07c3bb1469bee71bfdaef0 pool/main/k/kirigami-addons/qml6-module-org-kde-kirigamiaddons-delegates_1.7.0-1_amd64.deb
e1d997f81001d99b41eabbef41b12f2a34b5faea4cd7a1881690d9e6b8c3a2e3 pool/main/k/kirigami-addons/qml6-module-org-kde-kirigamiaddons-formcard_1.7.0-1_amd64.deb
KDE_PACKAGES

qt="$root/python/PySide6"
"$qt/qmllint" --version >&2
"$qt/lupdate" -version >&2
printf 'QMLLINT=%s/qmllint\nLUPDATE=%s/lupdate\nQMLLINT_IMPORT_PATH=%s/Qt/qml:%s/kde/usr/lib/x86_64-linux-gnu/qt6/qml\n' "$qt" "$qt" "$qt" "$root"
