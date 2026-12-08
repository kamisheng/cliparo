#!/bin/bash
# cargo run 的 runner：用固定的开发证书签名二进制后再启动。
# macOS 的辅助功能 / 输入监控授权与签名绑定，固定证书可以避免每次重编译后重新授权。
set -euo pipefail

BIN="$1"
shift

SIGN_IDENTITY="Cliparo Dev"

if codesign --force --timestamp=none --sign "$SIGN_IDENTITY" "$BIN" 2>/dev/null; then
  echo "[dev-run] 已用 ${SIGN_IDENTITY} 签名 $(basename "$BIN")"
else
  echo "[dev-run] 签名失败，继续以未签名状态启动（快捷键可能不生效）" >&2
fi

exec "$BIN" "$@"
