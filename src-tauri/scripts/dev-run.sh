#!/bin/bash
# cargo run 的 runner：先把二进制用固定的开发证书签名，再启动它。
#
# 为什么需要：cargo 链接出来的二进制默认是 ad-hoc 签名，每次重新编译签名都会变，
# macOS 的「辅助功能 / 输入监控」授权是按签名绑定的，于是每编译一次权限就失效，
# 结果就是 Cmd+Shift+V 拦截不到事件、面板弹不出来。
#
# 固定证书（Cliparo Dev）签名后，指定的代码要求是
#   identifier cliparo and certificate root = H"…"
# 跟代码内容无关，重编译不会掉权限。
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
