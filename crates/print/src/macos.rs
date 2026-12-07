//! macOS 打印后端：PDFKit 载入 PDF → `NSPrintOperation` 弹系统打印面板 → 出纸。
//!
//! 为什么不只是 `lp`：`lp` 是静默送队列，用户没法选打印机 / 份数 / 纸型。
//! 这里走 AppKit 正规链路，「打印…」直接弹系统面板，和 Windows 版 `PrintDlgW` 体验一致。
//!
//! 1:1 靠 `PDFPrintScalingMode::PageScaleNone`：PDF 里 200mm 就是 200mm，不让系统按可打印区缩放。
//! 版面本身已经把 4mm 边距画进 A4，所以这里把 NSPrintInfo 的边距全部清零，否则系统会再缩一圈。
//!
//! 任何一步失败（非主线程、PDF 载入失败等）都自动回退到 `cups::print_pdf` 静默直打，
//! 保证「点了总有反应」。

use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::NSPrintInfo;
use objc2_foundation::{NSData, NSSize, NSString};
use objc2_pdf_kit::{PDFDocument, PDFPrintScalingMode};

/// A4 纵向，单位 point（1pt = 1/72 inch）。210mm = 595.276pt，297mm = 841.890pt。
const A4_PT_W: f64 = 595.275_6;
const A4_PT_H: f64 = 841.889_8;

/// 打印入口：`show_panel = true` 弹系统面板，`false` 直接送默认打印机。
///
/// **不要在 egui 的 `update()` 里直接调它**：`runOperation` 会进入 AppKit 模态循环，
/// 循环里 winit 排队的 block 会被执行，导致同一帧内 `update()` 被重入 → panic，
/// 而 block 里 panic 不能 unwind，进程直接 `abort`（见 2026-12-07 崩溃报告）。
/// 界面线程请用 [`print_pdf_async`]。
pub fn print_pdf(pdf: &[u8], job: &str, show_panel: bool) -> Result<String, String> {
    match via_print_operation(pdf, job, show_panel) {
        Ok(msg) => Ok(msg),
        Err(e) => match super::cups::print_pdf(pdf, job, None) {
            Ok(msg) => Ok(format!("{msg}（系统打印面板不可用，已直接送打印队列：{e}）")),
            Err(e2) => Err(format!("系统打印面板：{e}；直接送队列也失败：{e2}")),
        },
    }
}

/// 异步打印：把弹面板这件事投到主队列，**等当前这一帧画完再弹**。
///
/// 为什么必须这样：`NSPrintOperation.runOperation()` 是阻塞的模态循环，
/// 在 egui 的 `update()` 里调用它，模态循环会重入 winit 的事件处理 →
/// 同一帧 `update()` 被调第二次 → egui/winit panic → C block 里不能 unwind → `abort`。
/// 投递到主队列后，模态循环是在帧外开始的，重入就只是普通的一帧，不会撞车。
///
/// 结果通过回调回到调用方（回调在主线程执行）。
#[cfg(target_os = "macos")]
pub fn print_pdf_async<F>(pdf: Vec<u8>, job: String, show_panel: bool, done: F)
where
    F: FnOnce(Result<String, String>) + 'static,
{
    struct Job {
        pdf: Vec<u8>,
        job: String,
        show_panel: bool,
        done: Box<dyn FnOnce(Result<String, String>)>,
    }

    // libSystem 里没有 `dispatch_get_main_queue` 这个函数（C 里它是取 `_dispatch_main_q` 的宏），
    // 所以这里直接取主队列对象 + 用 `dispatch_async_f`（真实存在的符号，已验证可链接）。
    extern "C" {
        #[link_name = "_dispatch_main_q"]
        static DISPATCH_MAIN_Q: u8;
        fn dispatch_async_f(
            queue: *mut std::ffi::c_void,
            context: *mut std::ffi::c_void,
            work: extern "C" fn(*mut std::ffi::c_void),
        );
    }

    extern "C" fn run(ptr: *mut std::ffi::c_void) {
        // 指针是我们自己 Box::into_raw 出来的，这里收回所有权后立刻释放
        let Job {
            pdf,
            job,
            show_panel,
            done,
        } = unsafe { *Box::from_raw(ptr as *mut Job) };
        // 这里在 C block 里跑，panic 不能 unwind，会直接 abort 整个进程。
        // 兜一层 catch_unwind：真出意外也只回报一句错误，程序继续活着。
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            print_pdf(&pdf, &job, show_panel)
        }))
        .unwrap_or_else(|e| {
            let msg = e
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| e.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "未知错误".to_owned());
            Err(format!("打印时内部错误：{msg}"))
        });
        done(r);
    }

    let payload = Box::new(Job {
        pdf,
        job,
        show_panel,
        done: Box::new(done),
    });
    unsafe {
        let main_q = std::ptr::addr_of!(DISPATCH_MAIN_Q) as *mut std::ffi::c_void;
        dispatch_async_f(main_q, Box::into_raw(payload) as *mut std::ffi::c_void, run);
    }
}

fn via_print_operation(pdf: &[u8], job: &str, show_panel: bool) -> Result<String, String> {
    // NSPrintOperation 必须在主线程跑（AppKit 硬性要求），拿不到就交给调用方回退。
    let mtm = MainThreadMarker::new().ok_or("当前不在主线程，不能弹系统打印面板")?;

    let data = NSData::with_bytes(pdf);

    // initWithData: 返回 nil 说明 PDF 解析不了（正常不该发生，PDF 是我们自己写的）。
    let doc = unsafe { PDFDocument::initWithData(PDFDocument::alloc(), &data) }
        .ok_or("PDF 数据无法载入 PDFDocument")?;

    // 用独立的 printInfo，不动 sharedPrintInfo，避免污染后续打印。
    let info = NSPrintInfo::new();
    info.setPaperSize(NSSize::new(A4_PT_W, A4_PT_H));
    // 版面里已经含 4mm 边距，这里必须清零，否则系统会在外面再留一圈再缩放。
    info.setLeftMargin(0.0);
    info.setRightMargin(0.0);
    info.setTopMargin(0.0);
    info.setBottomMargin(0.0);
    info.setScalingFactor(1.0);
    info.setHorizontallyCentered(false);
    info.setVerticallyCentered(false);

    let op = unsafe {
        doc.printOperationForPrintInfo_scalingMode_autoRotate(
            Some(&info),
            PDFPrintScalingMode::PageScaleNone,
            false, // autoRotate：版面是纵向 A4，不转
            mtm,
        )
    }
    .ok_or("PDFDocument 创建打印任务失败")?;

    op.setShowsPrintPanel(show_panel);
    op.setShowsProgressPanel(true);
    op.setCanSpawnSeparateThread(false);
    let title = NSString::from_str(job);
    op.setJobTitle(Some(&title));

    // runOperation 是同步阻塞：面板关闭 / 任务提交后才返回，false 表示没打成。
    if op.runOperation() {
        Ok(if show_panel {
            "已送出打印".to_owned()
        } else {
            "已送入打印队列".to_owned()
        })
    } else if show_panel {
        // 弹了面板还返回 false，就是用户在面板里点了「取消」。
        // 这必须当成「正常结束」，**不能**当错误回退到 lp——否则一点取消反而真的出一张纸。
        Ok("已取消打印".to_owned())
    } else {
        // 没弹面板（静默直打）却失败，才允许回退到 CUPS 队列
        Err("打印被取消".to_owned())
    }
}

/// 打印机列表仍走 CUPS（`lpstat -p`），和系统打印面板里的列表一致。
pub fn list_printers() -> Vec<String> {
    super::cups::list_printers()
}

