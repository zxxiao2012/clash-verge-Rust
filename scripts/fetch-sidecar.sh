#!/usr/bin/env bash
# 下载 mihomo 内核与 Geo 资源到 dist/
# 用法: ./scripts/fetch-sidecar.sh <mihomo-name> <dist-dir>
set -euo pipefail

NAME="${1:?mihomo asset name, e.g. mihomo-linux-amd64-v2}"
DIST="${2:-dist}"

VER="$(curl -fsSL https://github.com/MetaCubeX/mihomo/releases/latest/download/version.txt | tr -d '[:space:]' | sed 's/^v//')"
echo "mihomo version: ${VER}"

mkdir -p "${DIST}/resources"
BASE="https://github.com/MetaCubeX/mihomo/releases/download/v${VER}"

EXT="gz"
case "${NAME}" in
  mihomo-windows-*) EXT="zip" ;;
esac

URL="${BASE}/${NAME}-v${VER}.${EXT}"
echo "download ${URL}"
if [ "${EXT}" = "gz" ]; then
  curl -fsSL "${URL}" | gunzip -c > "${DIST}/verge-mihomo"
else
  curl -fsSL "${URL}" -o /tmp/mihomo.zip
  unzip -o -j /tmp/mihomo.zip -d /tmp/mihomo-unz
  BIN="$(find /tmp/mihomo-unz -type f -name 'mihomo*' | head -n1)"
  cp "${BIN}" "${DIST}/verge-mihomo"
fi
chmod +x "${DIST}/verge-mihomo"

GEO="https://github.com/MetaCubeX/meta-rules-dat/releases/latest/download"
curl -fsSL "${GEO}/country.mmdb"      -o "${DIST}/resources/Country.mmdb"
curl -fsSL "${GEO}/GeoLite2-ASN.mmdb" -o "${DIST}/resources/ASN.mmdb"
curl -fsSL "${GEO}/geoip.dat"         -o "${DIST}/resources/geoip.dat"
curl -fsSL "${GEO}/geosite.dat"       -o "${DIST}/resources/geosite.dat"

echo "sidecar ready:"
ls -la "${DIST}" "${DIST}/resources"
