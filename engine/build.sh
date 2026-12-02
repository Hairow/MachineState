#!/bin/bash
# 构建 wasm 引擎到 web/pkg
# 用法: ./build.sh [--no-opt] [--dev] [--proxy]
#   --no-opt  跳过 wasm-opt（省约 4 分钟，产物略大）
#   --dev     构建 debug 版本
#   --proxy   走本地代理 127.0.0.1:7897（首次构建需下载 wasm-bindgen 时用）
set -euo pipefail

# 工具链：Homebrew 与 rustup 的 bin 都不在系统级 PATH 里
export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$PATH"

NO_OPT=0
DEV=0
for arg in "$@"; do
  case "$arg" in
    --no-opt) NO_OPT=1 ;;
    --dev)    DEV=1 ;;
    --proxy)  export HTTP_PROXY=http://127.0.0.1:7897
              export HTTPS_PROXY=http://127.0.0.1:7897
              export ALL_PROXY=http://127.0.0.1:7897 ;;
    -h|--help) sed -n '2,7p' "$0"; exit 0 ;;
    *) echo "未知参数: $arg"; exit 1 ;;
  esac
done

cd "$(dirname "$0")"

command -v wasm-pack >/dev/null || { echo "找不到 wasm-pack，检查 /opt/homebrew/bin"; exit 1; }
rustup target list --installed | grep -q wasm32-unknown-unknown \
  || rustup target add wasm32-unknown-unknown

ARGS=(build --target web --release --out-dir ../web/pkg)
[ "$NO_OPT" -eq 1 ] && ARGS+=(--no-opt)
[ "$DEV" -eq 1 ] && ARGS=(build --target web --dev --out-dir ../web/pkg) && [ "$NO_OPT" -eq 1 ] && ARGS+=(--no-opt)

echo "→ wasm-pack ${ARGS[*]}"
wasm-pack "${ARGS[@]}"
echo "✓ 产物: $(cd ../web/pkg && pwd)"
