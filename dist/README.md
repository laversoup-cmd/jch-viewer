# dist — 编译好的可执行文件

这里放**已编译**的成品，源码在仓库其他目录。

## Windows

| 文件 | 版本 | 平台 | 大小 | MD5 |
|---|---|---|---|---|
| `JCH查看器_v1.7_20261207.exe` | v1.7 | Windows x64 | 5,890,953 字节 | `b4b54b759e26144d582f9c5557fb00a5` |

- 单文件，PE32+ GUI 子系统，只依赖系统 DLL（无运行库要求）
- 双击即用，无需安装

## macOS

**没有**。Apple Silicon / Intel 的 `.app` 必须在 Mac 上本机构建，无法在 Windows 上交叉产出可执行文件。

在 Mac 上：

```bash
git clone https://github.com/laversoup-cmd/jch-viewer.git
cd jch-viewer
./build-mac.sh          # 产出 .app 与 zip
./verify-mac.sh         # 自检，期望 VERDICT: OK
```

中文字体需自行放入 `fonts/` 目录（`build-mac.sh` 会打包进 `Contents/Resources/fonts/`）。

## Windows 重新构建

```bash
cd jch-viewer
./build.sh
# 产物：target/release/ex9000.exe
```

需要 Rust 工具链（stable，MSVC 目标）。

## 注意

- 压缩包（`*.zip`）**不入库**，因为包内 `示例/*.JCH` 是真实订单数据
- 每次版本更新请新建文件名（带版本号与日期），不要覆盖旧文件，便于追溯
