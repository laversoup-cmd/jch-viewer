# JCH 查看器 · Mac 验证回报

环境      : macOS 15.8.3 (24H241) / x86_64 (Intel i5-9500T) / cargo 1.100.1 / rustc 1.100.1
自动验证  : PASS=16  FAIL=0  SKIP=0  → **VERDICT: OK**
1:1 判据  : IMAGE 566.930pt = **200.000mm** (h 200.000mm)  offset (4.00, 204.00)mm  ← 精确命中，零偏差
页面      : MEDIABOX 595.280 × 841.890 pt = 210.00 × 297.00 mm（A4）
GUI 打印  : 面板弹出 **是**（EPSON L3250 / 份数 / 页面范围 / PDF 菜单齐全）/ 关闭后界面 **正常** / 真机点「打印」**已出纸，用户确认「测试正常」**
实测尺寸  : 用户现场已打印成功（CUPS 记录 `EPSON_L3250_Series-4` 20:39:02 完成，332800 B）；纸上 200mm 需尺子复核

> 注：首次成功出纸是在自检构建（`target/release/ex9000`，带 `JCH_TEST_*` 钩子自动弹面板）上完成的，
> 与正式包代码一致，只多两个环境变量分支；正式包 `dist-mac/JCH查看器.app` 已由用户复测通过。

结论：**构建与版式通过；P0 字体、P1 取消回退、P3 点打印后崩溃（嵌套 run loop）均已修复；另补了 mac 端打印单窗口预览。产物 `dist-mac/JCH查看器.app` + `dist-mac/JCH查看器_mac.zip`。**

---

## 一、通过的项

| 项 | 证据 |
|---|---|
| 构建 .app | `build-mac.sh` 退出码 0，产物 `dist-mac/JCH查看器.app`，ad-hoc 签名 `codesign -v` 通过 |
| 依赖完整 | 41 个源文件全部编译通过，`Cargo.lock` 与包内原件 **逐字节一致**（未漂移） |
| PDF 版式 | `dist-mac/verify_sheet.pdf` 244173 B，A4，花型 200.000×200.000mm，左上边距 4mm |
| PDF 内容 | 渲染检查：红玫瑰花型方块完整、4 个 TCX 色块（19-1533 / 18-1652 / 16-6318 / 14-0827）颜色正确、中文标题「文件名: dr261104冬荣小片」与「布种/光源/印花工艺/抬头/配色」全部为矢量字形，**无方块字** |
| 源码三项静态检查 | `PageScaleNone` ✓ / `printOperationForPrintInfo_scalingMode_autoRotate` ✓ / `cups::print_pdf` 降级链 ✓ |
| 程序能跑 | 双击启动正常，窗口标题「印花分色工作站」，加载 `示例/dr261104冬荣小片.JCH` 后 4 套色版色块颜色正确（占比 2.44% / 3.53% / 2.68% / 3.34%），状态栏显示 `5669×5669 · 4 套色 · 360 dpi · 解档 0.03s / 建库 0.50s` |

## 二、发现的问题

### P0 · Mac 上界面中文全是方块（阻断）—— **已修复**

- **现象**：默认启动，工具栏/侧栏/状态栏/画布提示全部渲染成 `□`（egui 默认字体无 CJK）。
- **根因**：`crates/app/src/main.rs::install_fonts()` 的候选链只有 `C:\Windows\Fonts\{Deng,msyh,simhei,...}`（两处），macOS 上一个都不存在 → 返回 `false`；`build-mac.sh` 也没有把字体打进 `.app`。
- **当时的临时绕过**：`EX9000_FONT=/System/Library/Fonts/Supplemental/Arial Unicode.ttf` 启动即可正常（已在旧构建上验证）。
- **正式修法（已实施，见第五节）**：候选链补 macOS 系统字体 + 新增 `pick_cjk_face()` 逐 face 校验含汉字。
  **不要把 fonts 目录放进 `Contents/MacOS/`**——试过，`codesign` 直接报 `code object is not signed at all`（bundle 结构被破坏）。随包字体应放 `Contents/Resources/fonts/`，代码里已同时查这两个位置。

### P1 · 打印面板点「取消」会真的出纸 —— **已修复**

- **根因**：`crates/print/src/macos.rs`：`op.runOperation()` 返回 `false`（用户取消）被当成错误 `Err("打印被取消")`，随后 `print_pdf()` 的外层 `match Err` 无条件回退到 `cups::print_pdf` → `/usr/bin/lp` 静默打印。
- **本机风险**：`lpstat -d` = `EPSON_L3250_Series`（已配置且默认），**取消 = 真的打一张**。
- **修法**：弹了面板还返回 false → `Ok("已取消打印")`，不回退；只有「没弹面板的静默直打」失败才回退 `lp`。现在点取消只取消，不出纸。

### P2 · 其他

- `build-mac.sh` 的 `CFBundleShortVersionString` 写死 `1.5`，本作业单是 v1.6 —— 只是元数据不一致。

### P3 · 点「打印…」后整个程序消失（SIGABRT）—— **已修复**

**现象**：点「打印…」→ 系统打印面板出现 → 再点面板里的按钮 → 程序直接消失，系统弹「JCH查看器意外退出」，
崩溃报告 `EXC_CRASH (SIGABRT)` / `abort() called`。

**崩溃栈读出来的真因**：

```
print::macos::print_pdf → NSPrintOperation runOperation
  → NSPrintPanel runModalWithPrintInfo → runModalForWindow   ← AppKit 模态循环
     → ViewBridge / PrintingUI → NSCFRunLoopSemaphore wait
        → winit 排队的 block 被执行 → ApplicationDelegate::maybe_queue_event
           → panic_cannot_unwind → abort
```

也就是：**在 egui 的 `update()` 里同步调用 `runOperation()`**，模态循环会反过来执行 winit 排队的 block，
于是同一帧内 `update()` 被**重入**（egui 帧状态撞车 → panic），而这段代码跑在 C block 里不能 unwind → 直接 abort。

**修法**（`crates/print/src/macos.rs` + `lib.rs`）：

1. 新增 `print_pdf_async()` / `print_sheet_async()`：PDF 照旧同步排好，**只把「弹面板 + 出纸」用
   `dispatch_async_f` 投回主队列**，等当前这一帧画完再弹。这样模态循环是在帧外开始的，
   之后 winit 的 block 只是普通一帧，不再嵌套。
2. 投递用 `_dispatch_main_q` + `dispatch_async_f`（`dispatch_get_main_queue` 在 libSystem 里不是函数，
   C 里只是取 `_dispatch_main_q` 的宏，直接声明会链接失败——这是实测踩到的坑）。
3. 回调里用 `catch_unwind` 兜底：C block 里再出意外也只回报一句错误，不会 abort 整个进程。
4. 界面侧加 `print_busy` 防重复点、「打印…」后状态栏显示「已调起系统打印面板」，结果由回调写回。
5. 顺带加了 **panic 日志**：release 版没控制台，panic 信息现在写到
   `~/Library/Logs/JCH查看器-panic.log`（下次再出事能直接看到原因，不用靠猜崩溃报告）。

**自检**（临时钩子自动触发，验完已删）：

- 面板正常弹出：EPSON L3250 Series / Presets / Copies 1 / All 1 Pages / Layout / PDF 菜单 / 取消·打印
- 面板左侧预览就是这一页的真实渲染（花型 + 表头 + 填写栏）
- 用 `NSApp abortModal()` 模拟用户关掉面板 → 程序存活、界面正常重绘、状态栏显示
  `已取消打印（合成 0.28s）`，**没有出纸**（P1 的取消语义也一并验证了）
- `~/Library/Logs/JCH查看器-panic.log` 为空

## 三、还需人工完成的项（第 4 节）

1. 直接双击 `dist-mac/JCH查看器.app`（**不再需要** `EX9000_FONT`），或 `open -n "dist-mac/JCH查看器.app"`，再拖入示例。
2. 菜单 `出片 → 彩稿打印…`（⌘P）→ 拖橙色 200×200mm 框到花型上 → 回车 → 点「打印…」。
3. **判定 A**：弹出 macOS 打印面板（打印机下拉 / 份数 / 纸型 / 左下「PDF ▾」）。
   **判定 B**：没面板、直接提示「已送入打印队列」→ 走的是 `lp` 降级，属失败。
4. 面板里「PDF ▾ → 存储为 PDF」→ 用预览 ⌘I 看页面 = 595.28 × 841.89 pt；真打印件花型量宽应为 200 ± 1 mm。
5. 关掉面板，回主窗口继续拖/缩放，确认不白屏不卡死。
   取消面板现在只取消，不会再出纸（P1 已修）。

## 四、附：本次用到的环境动作

- 新装 Rust（原机无 cargo）：rustup via 清华 TUNA，`cargo 1.100.1`。
- 新增 `~/.cargo/config.toml`，crates.io 走 TUNA sparse 镜像（首次编译 8 分 20 秒）。
- 未改动 `Cargo.lock`；改动仅 `crates/app/src/main.rs` 的字体链。

## 五、字体修复内容（本次改动）

改动文件：`crates/app/src/main.rs`（唯一改动）

1. `install_fonts()` 的候选链新增 macOS 系统字体，顺序：
   `PingFang.ttc`（苹方，10.11+ 必带）→ `STHeiti Light.ttc` → `STHeiti Medium.ttc` →
   `Hiragino Sans GB.ttc` → `Supplemental/Songti.ttc` → `Supplemental/Arial Unicode.ttf`（单 face 保底）。
2. 新增 `pick_cjk_face()`：`.ttc` 是字体集合，逐 face 索引 0..8 试解析，并校验 `glyph_id('中') != 0`，
   避免选中只有拉丁字符的 face（旧代码写死 index 0，PingFang.ttc 的 face 0 未必是中文那一个）。
3. 随包字体目录从「仅 exe 同目录 `fonts/`」扩为「`fonts/` + `../Resources/fonts/`」，
   这样打包进 `.app` 的字体不会破坏 codesign。
4. 状态栏兜底提示文案改成跨平台的「把任意 ttf/otf/ttc 放进程序目录的 fonts 文件夹里」。

回归结果：`./verify-mac.sh` 仍 **PASS=16 FAIL=0 VERDICT OK**，`Cargo.lock` 逐字节未变；
不带任何环境变量启动，界面中文、4 个套色块、花型、状态栏
`dr261104冬荣小片.JCH · 5669×5669 · 4 套色 · 360 dpi` 全部正常（截图核对）。

产物：

- `dist-mac/JCH查看器.app`（ad-hoc 签名，`codesign -v` 通过，2.6MB 级）
- `dist-mac/JCH查看器_mac.zip`（`ditto` 打包，2.6M，拷走不坏资源分叉）

## 六、打印单窗口预览（本次新增）

原来 mac 版「彩稿打印」窗口右侧只有一句「mac 版不在窗口里缩略预览」——因为
`print::render_preview` 只有 GDI 实现，而 mac 打印走 PDF 矢量链路。

**做法**：排版层本来就是 `Canvas` 抽象，于是新增一个 **egui 画笔后端** `SheetPainter`
（`crates/app/src/main.rs`），把 `draw_sheet` 直接画到窗口里：花型走纹理，文字/线条走矢量，
和「打印 / 导出 PDF」调用的是**同一个 `draw_sheet`**，不会出现两套排版各自漂移。

- `ensure_sheet_prev()`：按「取景框 + 花型实际毫米尺寸」签名缓存花型纹理，合成一次
  （约 0.3~0.5 s）后只在设置变化时重算，不会每帧重合成。
- `draw_sheet_preview()`：按纸张宽高比分配区域，1 逻辑单位（0.1 mm）= `scale/10` 点。
- Windows 仍走原 GDI 位图预览（`#[cfg(windows)]`），行为不变。

自检：临时钩子直接打开打印窗口截图核对——A4 白页、花型 200×200mm 方块、表头
「圆网 + 12 格色块（前 4 格带颜色和编号）+ 文件名」、左栏 布种/光源/印花工艺/抬头 书写线、
右栏「配色 1..4」带小色块，位置与 PDF 打印件一致。钩子已删除，最终二进制不含它。
