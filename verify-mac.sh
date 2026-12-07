#!/usr/bin/env bash
# JCH 查看器 · Mac 版自动验证脚本（给 agent 用）
#
# 用法：  chmod +x verify-mac.sh && ./verify-mac.sh
# 判定：  看最后 RESULT 段，VERDICT: OK / FAIL
# 说明：  只覆盖「可自动判定」的项；GUI 打印面板必须人工确认，见 AGENT_MAC_VERIFY.md 第 4 节
#
# 本脚本不修改任何源码，只在 dist-mac/ 与 target/ 下产生构建产物。

set -u
cd "$(dirname "$0")" || exit 1

PASS=0
FAIL=0
SKIP=0
ok()   { printf 'PASS  %s\n' "$*"; PASS=$((PASS + 1)); }
bad()  { printf 'FAIL  %s\n' "$*"; FAIL=$((FAIL + 1)); }
skip() { printf 'SKIP  %s\n' "$*"; SKIP=$((SKIP + 1)); }

APP="dist-mac/JCH查看器.app"
SAMPLE="示例/dr261104冬荣小片.JCH"
PDFOUT="dist-mac/verify_sheet.pdf"
BUILD_LOG="/tmp/jch_build.log"
PDF_LOG="/tmp/jch_pdf.log"

echo "############ 0. 环境 ############"
export PATH="$HOME/.cargo/bin:$PATH"

if command -v cargo >/dev/null 2>&1; then
    ok "cargo 可用：$(cargo -V 2>&1)"
else
    bad "找不到 cargo —— 先装 rustup（见 AGENT_MAC_VERIFY.md 第 2 节）"
fi

if xcode-select -p >/dev/null 2>&1; then
    ok "Xcode 命令行工具：$(xcode-select -p 2>/dev/null)"
else
    bad "缺 Xcode 命令行工具 —— 执行 xcode-select --install"
fi

if command -v python3 >/dev/null 2>&1; then
    ok "python3 可用：$(python3 -V 2>&1)"
    HAVE_PY=1
else
    skip "没有 python3 —— PDF 尺寸检查会跳过（仅影响自动判定，不影响程序本身）"
    HAVE_PY=0
fi

[ -f "$SAMPLE" ] && ok "示例文件存在：$SAMPLE" || bad "缺示例文件 $SAMPLE"

echo
echo "############ 1. 构建 .app ############"
if ./build-mac.sh >"$BUILD_LOG" 2>&1; then
    ok "build-mac.sh 退出码 0"
else
    bad "build-mac.sh 失败 —— 日志尾部如下，完整日志 $BUILD_LOG"
    tail -n 20 "$BUILD_LOG"
fi

if [ -x "$APP/Contents/MacOS/JCH查看器" ]; then
    ok "可执行文件就位：$APP/Contents/MacOS/JCH查看器"
else
    bad "可执行文件缺失或无可执行位：$APP/Contents/MacOS/JCH查看器"
fi

if [ -f "$APP/Contents/Info.plist" ]; then
    ok "Info.plist 存在"
else
    bad "Info.plist 缺失"
fi

if command -v codesign >/dev/null 2>&1; then
    if codesign -v "$APP" 2>/dev/null; then
        ok "签名有效（ad-hoc，本机可直接打开）"
    else
        skip "签名校验未通过（不阻断本机运行，首次需右键→打开）"
    fi
fi

echo
echo "############ 2. 打印单 PDF（版式与 1:1） ############"
if cargo build --release -p ex9000-app --bin jchpdf >/dev/null 2>&1; then
    ok "jchpdf 自检工具编译成功"
else
    bad "jchpdf 编译失败（cargo build --release -p ex9000-app --bin jchpdf）"
fi

if ./target/release/jchpdf "$SAMPLE" "$PDFOUT" >"$PDF_LOG" 2>&1; then
    ok "PDF 生成成功（含中文字体查找）"
    sed -n '1,3p' "$PDF_LOG" | sed 's/^/      | /'
else
    bad "PDF 生成失败 —— 日志尾部："
    tail -n 10 "$PDF_LOG"
fi

if [ "$HAVE_PY" = "1" ] && [ -f "$PDFOUT" ]; then
    RES=$(python3 - "$PDFOUT" <<'PY'
import re, sys
raw = open(sys.argv[1], 'rb').read().decode('latin1')

mb = re.search(r'/MediaBox\s*\[\s*([\d.]+)\s+([\d.]+)\s+([\d.]+)\s+([\d.]+)', raw)
if mb:
    w, h = float(mb.group(3)), float(mb.group(4))
    print("MEDIABOX %.3f x %.3f pt = %.2f x %.2f mm" % (w, h, w * 25.4 / 72, h * 25.4 / 72))
    if abs(w - 595.276) < 1.0 and abs(h - 841.890) < 1.0:
        print("MEDIABOX_OK")
else:
    print("MEDIABOX_MISSING")

im = re.search(r'q\s+([\d.]+)\s+0\s+0\s+(-?[\d.]+)\s+([\d.]+)\s+([\d.]+)\s+cm\s+/Im\d+\s+Do', raw)
if im:
    w = abs(float(im.group(1)))
    hh = abs(float(im.group(2)))
    x, y = float(im.group(3)), float(im.group(4))
    mm = w * 25.4 / 72
    print("IMAGE %.3fpt = %.3fmm (h %.3fmm)  offset (%.2f, %.2f)mm"
          % (w, mm, hh * 25.4 / 72, x * 25.4 / 72, y * 25.4 / 72))
    if abs(mm - 200.0) < 0.1:
        print("IMAGE_OK")
else:
    print("IMAGE_MISSING")
PY
)
    echo "$RES" | sed 's/^/      | /'
    echo "$RES" | grep -q "^MEDIABOX_OK" && ok "页面是 A4（595.28 x 841.89 pt）" \
                                        || bad "页面尺寸不是 A4 —— 见上面 MEDIABOX 行"
    echo "$RES" | grep -q "^IMAGE_OK"   && ok "花型 1:1（200.000mm ±0.1）" \
                                        || bad "花型尺寸偏差 —— 见上面 IMAGE 行"
else
    [ "$HAVE_PY" = "0" ] && skip "跳过 PDF 尺寸检查（无 python3）" \
                         || skip "跳过 PDF 尺寸检查（PDF 不存在）"
fi

echo
echo "############ 3. 源码完整性 ############"
[ -f "crates/print/src/macos.rs" ] && ok "macos.rs 存在" || bad "缺 crates/print/src/macos.rs"
grep -q "PageScaleNone" "crates/print/src/macos.rs" 2>/dev/null \
    && ok "macOS 后端用 PageScaleNone（不缩放）" \
    || bad "macos.rs 里没有 PageScaleNone —— 1:1 会失效，不要改成字面量 2"
grep -q "printOperationForPrintInfo_scalingMode_autoRotate" "crates/print/src/macos.rs" 2>/dev/null \
    && ok "走 NSPrintOperation（系统打印面板）" \
    || bad "没有 NSPrintOperation 调用"
grep -qE "cups::print_pdf" "crates/print/src/macos.rs" 2>/dev/null \
    && ok "保留 CUPS 降级链" \
    || skip "未发现降级链（可选）"

echo
echo "############ RESULT ############"
echo "PASS=$PASS  FAIL=$FAIL  SKIP=$SKIP"
if [ "$FAIL" -eq 0 ]; then
    echo "VERDICT: OK"
    echo "自动化项全过。仍需人工确认 GUI 打印面板：见 AGENT_MAC_VERIFY.md 第 4 节。"
else
    echo "VERDICT: FAIL"
    echo "先修上面 FAIL 项；排错对照 AGENT_MAC_VERIFY.md 第 5 节。"
fi
[ "$FAIL" -eq 0 ] || exit 1
