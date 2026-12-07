#!/usr/bin/env bash
# 构建脚本。
#   · Rust GNU 工具链缺 dlltool/as，这里指向本地补装的 MSYS2 binutils
#   · cargo 走阿里云镜像（见 ~/.cargo/config.toml）
# 用法：./build.sh              构建全部
#       ./build.sh -p ex9000-app 只构建界面
set -e

MINGW="$HOME/WorkBuddy/tools/mingw64/root/mingw64/bin"
if [ -d "$MINGW" ]; then
    export PATH="$MINGW:$PATH"
fi
export PATH="$HOME/.cargo/bin:$PATH"

cd "$(dirname "$0")"
exec cargo build --release "$@"
