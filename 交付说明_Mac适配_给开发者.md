# JCH 查看器 · Mac 版验证与修复说明

> 给原始开发者：这份文档记录我在一台 Intel Mac 上做的构建验证、4 处代码改动、以及需要你复核的风险点。
> 所有改动只碰 mac 相关分支，`Cargo.lock` 未动，Windows 侧逻辑未改。

---

## 0. 结论

| 项 | 结果 |
|---|---|
| 构建 | `build-mac.sh` 通过，`.app` + ad-hoc 签名有效 |
| 自动验证 `verify-mac.sh` | **PASS=16 FAIL=0 → VERDICT: OK** |
| 1:1 判据 | `IMAGE 566.930pt = 200.000mm`（零偏差），MediaBox A4 595.28×841.89pt |
| 打印面板 | 弹出正常（打印机 / 份数 / 页面范围 / PDF 菜单齐全） |
| 真机出纸 | **成功**，CUPS 记录 `EPSON_L3250_Series-4` 完成 332800 B |
| 崩溃 | 修复前点 Print 必崩（SIGABRT）；修复后无崩溃报告、panic 日志为空 |

改动集中在 3 个文件：

```
crates/app/src/main.rs        字体链 / 打印调用 / 窗口预览 / panic 日志
crates/print/src/macos.rs     取消语义 / 异步弹面板
crates/print/src/lib.rs       新增 print_sheet_async()
```

环境：macOS 15.8.3 (24H241) / x86_64 (i5-9500T) / rustc 1.100.1 / Xcode CLT。
（机器原本没装 Rust，用清华 TUNA 镜像装的；crates.io 也配了 TUNA sparse 镜像。）

---

## 1. P0 · 界面中文全是方块

**文件**：`crates/app/src/main.rs` — `install_fonts()`（L55）、新增 `pick_cjk_face()`（L25）

**现象**：macOS 上启动后工具栏 / 侧栏 / 状态栏全部渲染成 `□`。

**根因**：`install_fonts()` 的候选链只有 `C:\Windows\Fonts\{Deng,msyh,simhei,...}`（两处），
macOS 上一个都不存在 → 返回 `false` → egui 默认字体没有 CJK。`build-mac.sh` 也没打包字体。

**修法**：

1. 追加 macOS 候选，顺序为
   `PingFang.ttc` → `STHeiti Light/Medium.ttc` → `Hiragino Sans GB.ttc` →
   `Supplemental/Songti.ttc` → `Supplemental/Arial Unicode.ttf`（单 face 保底）。
2. 新增 `pick_cjk_face()`：`.ttc` 是字体集合，逐 face 索引 0..8 试解析，
   **并要求 `glyph_id('中') != 0`**。原来的代码写死 index 0——`PingFang.ttc` 的 face 0 未必是中文那一个，
   只加路径不修这里，仍可能选到只有拉丁字符的 face。
3. 随包字体从「仅 exe 同目录 `fonts/`」扩为「`fonts/` + `../Resources/fonts/`」。
   实测：把 fonts 放进 `Contents/MacOS/` 会让 `codesign` 直接报
   `code object is not signed at all`（bundle 结构被破坏），所以必须走 Resources。
4. 状态栏兜底文案改成跨平台说法（原来写的是 `fonts\`）。

**验证**：不带任何环境变量启动，界面全中文，示例 4 套色块颜色正确。

---

## 2. P1 · 打印面板点「取消」反而出纸

**文件**：`crates/print/src/macos.rs` — `via_print_operation()` 尾部

**根因**：`op.runOperation()` 返回 `false`（用户在面板里点取消）被当成错误 `Err("打印被取消")`，
而外层 `print_pdf()` 的 `match Err` 是**无条件**回退 `cups::print_pdf` → `/usr/bin/lp` 静默打印。
本机默认打印机是 EPSON L3250，所以「取消」= 真的打一张。

**修法**：

```rust
if op.runOperation() {
    Ok(if show_panel { "已送出打印" } else { "已送入打印队列" }.to_owned())
} else if show_panel {
    // 弹了面板还返回 false = 用户取消。必须当正常结束，绝不能回退到 lp
    Ok("已取消打印".to_owned())
} else {
    // 只有「没弹面板的静默直打」失败才允许回退队列
    Err("打印被取消".to_owned())
}
```

**验证**：用 `NSApp abortModal()` 模拟关面板 → 状态栏显示 `已取消打印`，CUPS 无新作业。

---

## 3. P3 · 点「打印」后进程 SIGABRT（最严重）

**文件**：`crates/print/src/macos.rs` 新增 `print_pdf_async()`（L46）、
`crates/print/src/lib.rs` 新增 `print_sheet_async()`（L67）、
`crates/app/src/main.rs` 调用点 `print_sheet_now()`（L1092）

**现象**：点「打印…」→ 系统打印面板出现 → 再点面板里的按钮 → 进程消失，
系统崩溃报告 `EXC_CRASH (SIGABRT)` / `abort() called`。

**崩溃栈读出来的真因**：

```
print::macos::print_pdf → NSPrintOperation runOperation
  → NSPrintPanel runModalWithPrintInfo → runModalForWindow     ← AppKit 模态循环
     → ViewBridge / PrintingUI → NSCFRunLoopSemaphore wait
        → winit 排队的 block 被执行 → ApplicationDelegate::maybe_queue_event
           → panic_cannot_unwind → abort
```

也就是：**在 egui 的 `update()` 里同步调用了会进 AppKit 模态循环的 API**。
模态循环会反过来执行 winit 排队的 block，于是同一帧内 `update()` 被**重入**
（egui 帧状态撞车 → panic），而这段代码跑在 C block 里不能 unwind → 直接 abort。

**修法**：

1. 新增 `print_pdf_async()`：PDF 照旧同步排好，**只把「弹面板 + 出纸」投回主队列**，
   等当前帧画完再弹。模态循环在帧外开始，之后 winit 的 block 只是普通一帧，不再嵌套。
2. 投递用 `dispatch_async_f`。**这里有个坑**：libSystem 里没有 `dispatch_get_main_queue`
   这个函数（C 里它只是取 `_dispatch_main_q` 的宏），Rust 直接 `extern` 声明会
   `Undefined symbols`。正确写法：

```rust
extern "C" {
    #[link_name = "_dispatch_main_q"]
    static DISPATCH_MAIN_Q: u8;
    fn dispatch_async_f(q: *mut c_void, ctx: *mut c_void, work: extern "C" fn(*mut c_void));
}
let main_q = std::ptr::addr_of!(DISPATCH_MAIN_Q) as *mut c_void;
```

3. 回调里套 `catch_unwind`：C block 里再出意外也只回报一句错误，不会 abort 整个进程。
4. 界面侧加 `print_busy` 防重复点，结果由回调写回状态栏（`Arc<Mutex<Option<String>>>` + `ctx.request_repaint()`）。
5. 同步版 `print_sheet()` 保留给 Windows（GDI 路径不变）。

**验证**：面板正常弹出 → 点 Print → 真机出纸；崩溃报告无新增；panic 日志为空。

---

## 4. 新增 · mac 窗口内打印单预览

**文件**：`crates/app/src/main.rs` — `SheetPainter`（L153）、
`ensure_sheet_prev()`（L1298）、`draw_sheet_preview()`（L1340）

**背景**：原来「彩稿打印」窗口右侧只有一句「mac 版不在窗口里缩略预览」，
因为 `print::render_preview()` 只有 GDI 实现，而 mac 打印走 PDF 矢量链路。

**做法**：不给 mac 再造一套位图后端（会多一份会漂移的绘制代码），
而是给 `Canvas` 抽象加一个 **egui 画笔后端** `SheetPainter`，把 `draw_sheet()` 直接画到窗口里：
花型走纹理，文字/线条走矢量，**和「打印 / 导出 PDF」调用的是同一个 `draw_sheet`**。

- `ensure_sheet_prev()`：按「取景框 + 花型实际毫米尺寸」签名缓存花型纹理，
  合成一次（约 0.3~0.5 s）后只在设置变化时重算，不会每帧重合成。
- `draw_sheet_preview()`：按纸张宽高比分配区域，1 逻辑单位（0.1 mm）= `scale/10` 点。
- Windows 仍走原 GDI 位图预览，`SheetPainter` 及两个新方法都用 `#[cfg(not(windows))]` 门控。

**验证**：截图核对——A4 白页、花型 200×200mm、表头「圆网 + 12 格色块（前 4 格带色带编号）+ 文件名」、
左栏 布种/光源/印花工艺/抬头 书写线、右栏 配色 1..4 带小色块，位置与 PDF 打印件一致。

---

## 5. 附带 · panic 日志

**文件**：`crates/app/src/main.rs` — `install_panic_log()`（L292），在 `main()` 开头调用

release 版是纯 GUI 没有控制台，panic 信息默认直接消失，崩溃报告里只剩一句 `abort()`。
现在 panic 会同时写进 `~/Library/Logs/JCH查看器-panic.log`，下次出问题能直接看到原因。

---

## 6. 需要你确认 / 我没做的

1. **Windows 未编译回归**。本次只在 macOS 上构建。所有新增代码都用 `#[cfg(not(windows))]` 门控，
   `print_sheet()` 的 GDI 路径未改，但请务必在 Windows 上跑一次 `cargo build` 和打印自检。
2. **纸上 200mm 未用尺子复核**。若打印件花型偏小，说明打印机不可打印边距 > 4mm：
   把 `crates/print/src/sheet.rs` 的 `Sheet.margin_mm`（默认 4.0）提到 5.0 重编；
   注意 margin 超过 5mm 就装不下 200mm（A4 宽 210 − 2×5 = 200 已是极限）。
3. `build-mac.sh` 里 `CFBundleShortVersionString` 还是 `1.5`，作业单是 v1.6，只是元数据不一致。
4. **1:1 相关的不可动项全部保持原样**：`PDFPrintScalingMode::PageScaleNone`、
   `NSPrintInfo` 四个 margin 全 `0.0`、`setScalingFactor(1.0)`、`sheet.rs` 坐标单位 0.1mm。

---

## 7. 复现

```bash
cd <包根目录>
chmod +x build-mac.sh verify-mac.sh
./verify-mac.sh        # 期望 PASS=16 FAIL=0  VERDICT: OK
./build-mac.sh --zip   # 产出 dist-mac/JCH查看器.app 与 JCH查看器_mac.zip
```

首次编译约 3–10 分钟（下载依赖），之后约 20 秒。
