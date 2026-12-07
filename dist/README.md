# dist — 安装包入口

**本目录不放二进制文件。** 编译好的成品统一放在 GitHub Releases。

## 下载

到仓库的 Releases 页面，按版本号下载。

| 平台 | 文件 | 说明 |
|---|---|---|
| Windows x64 | `JCH-Viewer_v1.7_win64.zip` | 解压即用，无需安装、无需运行库 |
| macOS | `JCH-Viewer_v1.7_mac.zip` | 解压得 `.app`，直接双击；首次打开若被 Gatekeeper 拦，右键 → 打开 |

> 文件名统一用 ASCII，别用中文。GitHub 上传附件时会把非 ASCII 字符替换成 `._`，`JCH查看器_v1.7_mac.zip` 会变成 `JCH._mac.zip`。

## 为什么二进制不进本目录

三个原因，都是踩过的坑：

1. **网页上传会丢权限位** — GitHub 网页上传不保留 Unix 执行位，`.app/Contents/MacOS/` 下的主程序会被存成 `644`，Mac 上下载后双击无反应。Release 附件是整包 zip，权限位在压缩包内，不受影响。
2. **git 历史永久膨胀** — 每版 6 MB，一年几十版就是几百 MB，`git clone` 越来越慢。Release 附件不占 git 历史。
3. **二进制无法审查** — 源码改动 diff 一目了然，二进制改动只能整包替换。

本仓库只保留源码（< 200 KB），clone 与推送都是秒级。

## 自己构建

### Windows

```bash
./build.sh
# 产物：target/release/ex9000.exe
```

需要 Rust stable + MSVC 目标。

### macOS

Apple Silicon / Intel 的 `.app` **必须在 Mac 上构建**，Windows 无法交叉产出可执行文件。

```bash
./build-mac.sh      # 产出 .app 与 zip（含 fonts/）
./verify-mac.sh     # 自检，期望 VERDICT: OK
```

中文字体放 `fonts/` 目录，`build-mac.sh` 会打包进 `Contents/Resources/fonts/`。

打包 zip 用 `ditto`，不要用 Finder 右键压缩：

```bash
ditto -c -k --sequesterRsrc --keepParent "JCH查看器.app" "JCH查看器_v1.7_mac.zip"
```

## 发布新版本

1. 改代码 → `git push` 源码
2. 打 tag：`git tag v1.8 && git push origin v1.8`
3. 网页 Releases → Draft a new release → 选 tag → 上传 zip → Publish

## 注意

- 仓库不入库任何 `*.zip`，因为包内 `示例/*.JCH` 是真实订单数据
- v1.7 的 Windows 单文件 exe 曾短暂放在本目录，已移至 Releases
