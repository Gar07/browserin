#!/usr/bin/env bash
set -euo pipefail

CEF_VERSION="158.0.7"
CEF_TAG="158.0.7+g8900448+chromium-158.0.8127.108"
ESC_TAG="158.0.7%2Bg8900448%2Bchromium-158.0.8127.108"

UNAME_S="$(uname -s)"
UNAME_M="$(uname -m)"

case "${UNAME_S}:${UNAME_M}" in
  Linux:x86_64)
    OS_NAME="linux"
    ASSET_PLATFORM="linux64"
    RUST_DIR_NAME="cef_linux_x86_64"
    DEFAULT_CACHE="${XDG_DATA_HOME:-$HOME/.local/share}/browserin-cef-cache"
    ;;
  Linux:aarch64|Linux:arm64)
    OS_NAME="linux"
    ASSET_PLATFORM="linuxarm64"
    RUST_DIR_NAME="cef_linux_aarch64"
    DEFAULT_CACHE="${XDG_DATA_HOME:-$HOME/.local/share}/browserin-cef-cache"
    ;;
  Darwin:arm64|Darwin:aarch64)
    OS_NAME="macos"
    ASSET_PLATFORM="macosarm64"
    RUST_DIR_NAME="cef_macos_aarch64"
    DEFAULT_CACHE="$HOME/Library/Caches/browserin-cef-cache"
    ;;
  Darwin:x86_64)
    OS_NAME="macos"
    ASSET_PLATFORM="macosx64"
    RUST_DIR_NAME="cef_macos_x86_64"
    DEFAULT_CACHE="$HOME/Library/Caches/browserin-cef-cache"
    ;;
  *)
    echo "Platform tidak didukung: ${UNAME_S} ${UNAME_M}" >&2
    exit 1
    ;;
esac

CEF_PATH="${CEF_PATH:-$DEFAULT_CACHE}"
FORCE="${1:-}"

ARCHIVE_NAME="cef_binary_${CEF_TAG}_${ASSET_PLATFORM}_minimal.tar.bz2"
BASE_URL="https://github.com/anomalyco/cef-builds/releases/download/${ESC_TAG}"
ARCHIVE_URL="${BASE_URL}/${ARCHIVE_NAME}"
SHA256_URL="${ARCHIVE_URL}.sha256"

VERSION_ROOT="${CEF_PATH}/${CEF_VERSION}"
TARGET_DIR="${VERSION_ROOT}/${RUST_DIR_NAME}"
MARKER_FILE="${TARGET_DIR}/.browserin-proprietary-codecs"

if [[ -f "${MARKER_FILE}" && "${FORCE}" != "--force" ]]; then
  echo "[OK] CEF proprietary codecs sudah terpasang di: ${TARGET_DIR}"
  exit 0
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

echo "[1/4] Mengunduh checksum & arsip CEF (${ASSET_PLATFORM}, proprietary_codecs=true)..."
curl -fL --retry 3 -o "${TMP_DIR}/${ARCHIVE_NAME}.sha256" "${SHA256_URL}"
curl -fL --retry 3 -o "${TMP_DIR}/${ARCHIVE_NAME}" "${ARCHIVE_URL}"

EXPECTED_HASH="$(awk '{print $1}' "${TMP_DIR}/${ARCHIVE_NAME}.sha256" | tr '[:upper:]' '[:lower:]')"
if command -v sha256sum >/dev/null 2>&1; then
  ACTUAL_HASH="$(sha256sum "${TMP_DIR}/${ARCHIVE_NAME}" | awk '{print $1}' | tr '[:upper:]' '[:lower:]')"
  ACTUAL_SHA1="$(sha1sum "${TMP_DIR}/${ARCHIVE_NAME}" | awk '{print $1}' | tr '[:upper:]' '[:lower:]')"
else
  ACTUAL_HASH="$(shasum -a 256 "${TMP_DIR}/${ARCHIVE_NAME}" | awk '{print $1}' | tr '[:upper:]' '[:lower:]')"
  ACTUAL_SHA1="$(shasum -a 1 "${TMP_DIR}/${ARCHIVE_NAME}" | awk '{print $1}' | tr '[:upper:]' '[:lower:]')"
fi

if [[ "${ACTUAL_HASH}" != "${EXPECTED_HASH}" ]]; then
  echo "Verifikasi SHA256 gagal: expected=${EXPECTED_HASH} actual=${ACTUAL_HASH}" >&2
  exit 1
fi
echo "[2/4] SHA256 terverifikasi (${ACTUAL_HASH})."

echo "[3/4] Mengekstrak arsip CEF..."
EXTRACT_ROOT="${TMP_DIR}/extract"
mkdir -p "${EXTRACT_ROOT}"
tar -xjf "${TMP_DIR}/${ARCHIVE_NAME}" -C "${EXTRACT_ROOT}"

INNER_DIR="${EXTRACT_ROOT}/cef_binary_${CEF_TAG}_${ASSET_PLATFORM}_minimal"
if [[ ! -d "${INNER_DIR}" ]]; then
  INNER_DIR="$(find "${EXTRACT_ROOT}" -mindepth 1 -maxdepth 1 -type d | head -n 1)"
fi

mkdir -p "${VERSION_ROOT}"
STAGE_DIR="${VERSION_ROOT}/stage_${RUST_DIR_NAME}"
rm -rf "${STAGE_DIR}"
mv "${INNER_DIR}/Release" "${STAGE_DIR}"

if [[ "${OS_NAME}" != "macos" && -d "${INNER_DIR}/Resources" ]]; then
  cp -a "${INNER_DIR}/Resources/." "${STAGE_DIR}/"
fi

for item in CMakeLists.txt cmake include libcef_dll CREDITS.html; do
  if [[ -e "${INNER_DIR}/${item}" ]]; then
    mv "${INNER_DIR}/${item}" "${STAGE_DIR}/${item}"
  fi
done

cat > "${STAGE_DIR}/archive.json" <<EOF
{
  "type": "minimal",
  "name": "${ARCHIVE_NAME}",
  "sha1": "${ACTUAL_SHA1}"
}
EOF
printf 'source=%s\nsha256=%s\n' "${ARCHIVE_URL}" "${ACTUAL_HASH}" > "${STAGE_DIR}/.browserin-proprietary-codecs"

echo "[4/4] Memasang ke ${TARGET_DIR}..."
rm -rf "${TARGET_DIR}"
mv "${STAGE_DIR}" "${TARGET_DIR}"

echo "[SELESAI] CEF dengan proprietary_codecs=true siap digunakan di: ${TARGET_DIR}"
