# JCH 查看器 · Mac 版验证作业单

> 读者：**要在一台 Mac 上执行验证的 agent**。
> 不是给人看的说明书（那是 `在mac上构建.txt`）。本文只写可执行步骤 + 判定标准 + 排错。
>
> 版本：v1.6 / 2026-12-07
> 前提：当前环境是 macOS。Windows 上无法完成本作业（缺 Apple 链接器与框架）。

---

## 0. 目标与边界

要验证的核心命题只有一条：

**点「打印…」→ 弹 macOS 系统打印面板 → 确认后出纸，且打印件花型是 200×200mm。**

拆成两类：

| 类别 | 能否自动判定 | 本文位置 |
|---|---|---|
| 构建产出 .app、PDF 版式与 1:1、签名、降级链存在 | 能，脚本判定 | 第 3 节 |
| 打印面板是否弹出、关闭后 UI 是否恢复、真机实测尺寸 | 不能，需人看屏幕 | 第 4 节 |

agent 的职责：**跑第 3 节，拿到 `VERDICT: OK/FAIL`；再按第 4 节引导人完成 GUI 项，并汇总回报。**

---

## 1. 本包文件清单

| 路径 | 作用 | 能否改 |
|---|---|---|
| `AGENT_MAC_VERIFY.md` | 本文 | — |
| `verify-mac.sh` | 自动验证脚本，输出 PASS/FAIL 与 VERDICT | 不改 |
| `build-mac.sh` | 构建 `.app`（ad-hoc 签名 + 可选 ditto zip） | 不改 |
| `在mac上构建.txt` | 给人看的安装/构建说明（含「已损坏」处理） | — |
| `Cargo.toml` / `Cargo.lock` | workspace 定义 / 依赖锁 | **不要动 Cargo.lock** |
| `crates/jch/` | 文件解析核心（纯 Rust，无平台依赖） | 只读 |
| `crates/print/` | 打印层：`sheet.rs` 排版、`gdi.rs`(win)、`pdf.rs`、`macos.rs`、`cups.rs`、`font.rs` | 只读 |
| `crates/app/` | egui 界面 + `ex9000`、`jchpdf`、`jchsheet` 三个 bin | 只读 |
| `crates/cli/` | 命令行工具（本作业用不到） | 只读 |
| `示例/dr261104冬荣小片.JCH` | 验证用样本（4 套色，2362×2362 @360dpi） | — |

---

## 2. 环境准备（只做一次）

按顺序做，每步判定期望输出。

### 2.1 Xcode 命令行工具

```bash
xcode-select -p
```

- 期望：输出 `/Library/Developer/CommandLineTools` 或 `/Applications/Xcode.app/Contents/Developer`
- 失败：执行 `xcode-select --install`，等弹窗装完再重跑

### 2.2 Rust

```bash
command -v cargo && cargo -V
```

- 期望：`cargo 1.7x` 以上
- 失败则装（国内网络建议先设镜像）：

```bash
export RUSTUP_DIST_SERVER=https://mirrors.tuna.tsinghua.edu.cn/rustup
export RUSTUP_UPDATE_ROOT=https://mirrors.tuna.tsinghua.edu.cn/rustup/rustup
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
export PATH="$HOME/.cargo/bin:$PATH"
```

### 2.3 python3（可选）

```bash
python3 -V
```

- 只有 PDF 尺寸判定用到；没有则该项记 SKIP，不影响程序本身。

---

## 3. 自动验证（agent 主任务）

```bash
cd <本包根目录>
chmod +x build-mac.sh verify-mac.sh
./verify-mac.sh
```

首次会下载依赖 + 完整编译，约 3–10 分钟；之后约 20 秒。

### 3.1 期望输出（关键行）

```
############ 0. 环境 ############
PASS  cargo 可用：cargo 1.xx ...
PASS  Xcode 命令行工具：/Library/Developer/CommandLineTools
PASS  python3 可用：Python 3.x
PASS  示例文件存在：示例/dr261104冬荣小片.JCH

############ 1. 构建 .app ############
PASS  build-mac.sh 退出码 0
PASS  可执行文件就位：dist-mac/JCH查看器.app/Contents/MacOS/JCH查看器
PASS  Info.plist 存在
PASS  签名有效（ad-hoc，本机可直接打开）

############ 2. 打印单 PDF（版式与 1:1） ############
PASS  jchpdf 自检工具编译成功
PASS  PDF 生成成功（含中文字体查找）
      | MEDIABOX 595.280 x 841.890 pt = 210.00 x 297.00 mm
      | MEDIABOX_OK
      | IMAGE 566.930pt = 200.000mm (h 200.000mm)  offset (4.00, 204.00)mm
      | IMAGE_OK
PASS  页面是 A4（595.28 x 841.89 pt）
PASS  花型 1:1（200.000mm ±0.1）

############ 3. 源码完整性 ############
PASS  macos.rs 存在
PASS  macOS 后端用 PageScaleNone（不缩放）
PASS  走 NSPrintOperation（系统打印面板）
PASS  保留 CUPS 降级链

############ RESULT ############
PASS=16  FAIL=0  SKIP=0
VERDICT: OK
```

### 3.2 判定规则

| 看到 | 结论 | 动作 |
|---|---|---|
| `VERDICT: OK` 且 `FAIL=0` | 自动项全过 | 转第 4 节（GUI 项） |
| 任一 `FAIL` | 构建或版式有问题 | 查第 5 节排错表 |
| `MEDIABOX_OK` 但 `IMAGE_MISSING` | PDF 内容流结构变了 | 报告，附 `dist-mac/verify_sheet.pdf` |
| 只有 `FAIL 找不到 cargo / 缺 Xcode` | 环境未装好 | 回第 2 节 |

**注意**：`IMAGE 566.930pt = 200.000mm` 是核心判据。这个数字偏了，打印出来就不是 1:1，即使其它全 PASS 也不能算过。

### 3.3 脚本对源码做的三项静态检查

脚本用 grep 确认三件事，任一 FAIL 都说明有人改错了代码：

1. `crates/print/src/macos.rs` 里有 `PageScaleNone`（不是字面量 `2`）
2. 有 `printOperationForPrintInfo_scalingMode_autoRotate`（走系统面板）
3. 有 `cups::print_pdf`（降级链还在）

---

## 4. 人工确认项（agent 引导人做，读结果）

自动项过了只证明**代码对**，不证明**打印真的能用**。以下必须有人看屏幕。

### 4.1 打开程序

```bash
open dist-mac/JCH查看器.app
```

- 若提示「无法验证开发者」：右键 → 打开 → 再点「打开」
- 若提示「已损坏」：`xattr -dr com.apple.quarantine "$(pwd)/dist-mac/JCH查看器.app"` 后重开

**判定**：主窗口出现，花型可见，左侧套色色块有颜色（不是全黑/全白）。

### 4.2 弹面板（最关键）

1. 菜单 出片 → 彩稿打印（或 Ctrl+P / ⌘P）
2. 画布上拖动橙色 200×200mm 框到有花型的位置，回车确认
3. 点左下角「打印…」

**判定 A（通过）**：弹出 macOS 打印面板（有打印机下拉、份数、纸型、左下「PDF ▾」按钮）。
**判定 B（失败）**：没有任何面板，直接提示「已送入打印队列」——说明降级到了 `lp`。
→ 让操作者按第 5 节 E3 处理，并把 `print_msg` 的文字回传。

### 4.3 1:1 实测（不需要真打印机）

在打印面板里：

1. 左下「PDF ▾」→ 存储为 PDF，存到桌面
2. 用「预览」打开，⌘I 看页面大小应是 **595.28 × 841.89 pt（210 × 297 mm）**
3. ⌘A 全选看一眼花型方块的宽高，或直接用尺子量真打印件

**判定**：花型方块宽 = **200mm ±1mm**。
偏小 → 打印机不可打印边距大于 4mm（改 `Sheet.margin_mm`，见第 6 节）。

### 4.4 关闭后界面恢复

关掉打印面板（取消），回到主窗口继续拖动/缩放花型。

**判定**：窗口能正常重绘、不卡死、不白屏。
若卡死 → 记录并回传，属于 AppKit 模态循环与 egui 事件循环的冲突，需要改造成异步打印。

---

## 5. 排错表

| 编号 | 症状 | 最可能原因 | 处置 |
|---|---|---|---|
| E1 | 构建报 `linker not found` / `framework not found` | 没装 Xcode 命令行工具 | `xcode-select --install` |
| E2 | 构建报依赖下载失败 | 网络 | 设 crates 镜像（阿里云 sparse），或重试 |
| E3 | 点打印没弹面板，直接出纸 | `MainThreadMarker::new()` 返回 None，或 PDF 载入失败，走了 `lp` | 看程序状态栏文字；在终端 `log stream --predicate 'process == "JCH查看器"'` 抓错误 |
| E4 | 面板弹出但打印件花型偏小 | 打印机不可打印边距 > 4mm | 把 `crates/print/src/sheet.rs` 的 `Sheet.margin_mm`（默认 4.0）提到 6.0 重编；注意 margin 超过 5mm 就装不下 200mm |
| E5 | 打印件是空白页 | PDF 生成成功但绘制失败 | 先跑 `./target/release/jchpdf 示例/... /tmp/t.pdf` 用预览看；空白则查 `pdf.rs` |
| E6 | 中文变方块 | 系统找不到可用中文字体 | `font.rs` 候选链会试 PingFang/Hiragino/STHeiti/Songti；报错则 `ls /System/Library/Fonts/Supplemental | grep -i Songti` |
| E7 | 首次打开提示「已损坏」 | 文件带 quarantine 标记 | `xattr -dr com.apple.quarantine <app路径>` |
| E8 | `cargo check` 在 mac 上通过但运行 panic | 类型对、运行时类不存在 | 本次已用 `objc2-pdf-kit` 类型化绑定，理论上不会；若发生，回传 panic 信息 |
| E9 | 编译提示 `unused dependency objc2-*`（Windows 上） | 依赖被 `cfg(target_os="macos")` 裁掉 | 正常，忽略 |

---

## 6. 不可改动项（改动会破坏已验证结论）

| 位置 | 值 | 为什么 |
|---|---|---|
| `crates/print/src/macos.rs` | `PDFPrintScalingMode::PageScaleNone` | 真值 **0**；写成字面量 `2` 会变成 `DownToFit`（会被缩小），编译器抓不到 |
| `crates/print/src/macos.rs` | `NSPrintInfo` 四个 margin 全 `0.0` | 版面自身已含 4mm 边距，不清零系统会再缩一圈 |
| `crates/print/src/macos.rs` | `setScalingFactor(1.0)` | 同上 |
| `crates/print/src/sheet.rs` | 坐标单位 0.1mm | 三端共用，改单位会让 Windows 与 Mac 版面不一致 |
| `Cargo.lock` | 保持随包版本 | 版本漂移可能导致 API 变更 |

允许调整的（属于产品参数，不属于验证结论）：

- `Sheet.margin_mm`：默认 4.0mm。A4 宽 210 − 2×4 = 202 ≥ 200，是 1:1 的物理前提。**改小会裁切，改大到 >5mm 就会装不下 200mm。**

---

## 7. 回报格式（agent 完成后回给用户）

```
环境      : macOS <版本> / <arm64|x86_64> / cargo <版本>
自动验证  : PASS=<n> FAIL=<n> SKIP=<n>  → VERDICT <OK|FAIL>
1:1 判据  : IMAGE <x>pt = <y>mm（期望 200.000）
GUI 打印  : 面板弹出 <是|否> / 关闭后界面 <正常|卡死>
实测尺寸  : <n>mm（期望 200±1）
异常      : <无 / 现象 + 日志片段>
结论      : 可用 / 需修复 <项>
```

若 `VERDICT: FAIL` 或 GUI 项失败，附 `dist-mac/verify_sheet.pdf` 与脚本完整输出。
