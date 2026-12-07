#!/usr/bin/env bash
# 在 macOS 上构建 JCH 查看器。
#
#   ./build-mac.sh            构建并打成 .app（自动 ad-hoc 签名，可直接双击）
#   ./build-mac.sh --zip      额外压一份 ditto zip（保留资源分叉，考走不坏）
#   ./build-mac.sh --intel    给 Intel Mac 编（默认编当前机器架构）
#
# 前提：装了 Xcode 命令行工具（xcode-select --install）和 Rust（rustup）。
# 首次在新机器上构建，cargo 会自己下依赖。
set -e
cd "$(dirname "$0")"

APP_NAME="JCH查看器"
BUNDLE_ID="com.dongrong.jchviewer"
DIST="dist-mac"

WANT_ZIP=0
TARGET_ARG=""
for a in "$@"; do
    case "$a" in
        --zip) WANT_ZIP=1 ;;
        --intel) TARGET_ARG="--target x86_64-apple-darwin" ;;
        --arm) TARGET_ARG="--target aarch64-apple-darwin" ;;
        *) echo "未知参数：$a"; exit 1 ;;
    esac
done

export PATH="$HOME/.cargo/bin:$PATH"
command -v cargo >/dev/null || { echo "找不到 cargo，请先装 Rust：https://rustup.rs"; exit 1; }
xcode-select -p >/dev/null 2>&1 || { echo "找不到 Xcode 命令行工具，先跑：xcode-select --install"; exit 1; }

echo "==> 编译（release）"
cargo build --release -p ex9000-app --bin ex9000 $TARGET_ARG

# 定位产物目录
if [ -n "$TARGET_ARG" ]; then
    TRIPLE="${TARGET_ARG#--target }"
    BIN="target/$TRIPLE/release/ex9000"
else
    BIN="target/release/ex9000"
fi
[ -f "$BIN" ] || { echo "构建产物不存在：$BIN"; exit 1; }

echo "==> 组装 .app"
APP="$DIST/$APP_NAME.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/$APP_NAME"
chmod +x "$APP/Contents/MacOS/$APP_NAME"

# 随包中文字体（可选）：必须放 Resources，放 MacOS/ 会破坏 bundle 结构、codesign 直接报错
if [ -d fonts ]; then
    cp -R fonts "$APP/Contents/Resources/fonts"
    echo "==> 已带上 fonts/（程序会优先用这份）"
fi

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>            <string>$APP_NAME</string>
    <key>CFBundleDisplayName</key>     <string>$APP_NAME</string>
    <key>CFBundleExecutable</key>      <string>$APP_NAME</string>
    <key>CFBundleIdentifier</key>      <string>$BUNDLE_ID</string>
    <key>CFBundlePackageType</key>     <string>APPL</string>
    <key>CFBundleShortVersionString</key> <string>1.7</string>
    <key>CFBundleVersion</key>         <string>1.7</string>
    <key>LSMinimumSystemVersion</key>  <string>11.0</string>
    <key>NSHighResolutionCapable</key> <true/>
    <key>NSPrincipalClass</key>        <string>NSApplication</string>
</dict>
</plist>
PLIST

# ad-hoc 签名：不签的话 Apple Silicon 上直接「已损坏」打不开。
# 这不是开发者签名，拷给别人仍需对方右键→打开（首次）。
echo "==> ad-hoc 签名"
codesign --force --sign - "$APP" 2>/dev/null || echo "（签名跳过：不影响本机运行）"

echo "==> 完成：$APP"
echo
echo "双击即可运行。若提示「已损坏」，在终端执行："
echo "  xattr -dr com.apple.quarantine \"$(pwd)/$APP\""

if [ "$WANT_ZIP" = "1" ]; then
    Z="$DIST/${APP_NAME}_mac.zip"
    rm -f "$Z"
    # ditto 保留 .app 的结构与权限，比 zip 命令可靠
    ditto -c -k --keepParent "$APP" "$Z"
    echo "==> 已打包：$Z ($(du -h "$Z" | cut -f1))"
fi
