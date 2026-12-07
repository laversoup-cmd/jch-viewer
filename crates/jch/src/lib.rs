//! JCH —— 印花分色文件格式（JC Com. File Format）读取库。
//!
//! 格式要点（依据对 EX9000 的逆向与实测）：
//! - 文件以 `GTAP` 开头；
//! - `0x0C..0x200` 区间为 XOR-CBC 加密的头部，解密后是 125 个 u32；
//! - 头部给出 版本 / 宽 / 高 / 通道数 / dpi / 段表（nch+1 个 start,end）；
//! - 每个通道独占一个段，段首 128 字节为通道描述（其中 w、h 各占一个 u32）；
//! - 段内从描述区之后某个偏移开始是 PackBits 变体的行程编码流；
//! - 解码后每条通道恰好 `ceil(w/8) * h` 字节，即 1bpp 位平面。
//!
//! 本库为独立实现，不含任何原程序代码。

use std::fmt;
use std::path::Path;

pub mod bitmap;
pub mod edit;
pub mod header;
pub mod layout;
pub mod palette;
pub mod pyramid;
pub mod render;
pub mod rle;
pub mod writer;

pub use bitmap::Plane;
pub use header::{Header, Seg};
pub use palette::{channel_of, plate_no, Palette, PRESETS};
pub use pyramid::{Level, PlanePyramid};
pub use writer::{rewrite, rewrite_resized, roundtrip, WriteReport};
pub use layout::{crop_plane, detect_repeat, fit_plane, safe_origin, tile_plane, tile_unit};

/// 解析或读取过程中的错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// 文件不是 JCH（缺少 GTAP 魔数）。
    BadMagic,
    /// 文件太短，连头部都不完整。
    Truncated { need: usize, got: usize },
    /// 头部里的通道数量不合理。
    BadChannelCount(u32),
    /// 头部里的图像尺寸不合理。
    BadDimensions { width: u32, height: u32 },
    /// 段表越界或非单调。
    BadSegmentTable { index: usize },
    /// 某个通道找不到编码流起点。
    StreamNotFound { channel: usize, window: usize },
    /// 解码结果长度与 w*h 不符。
    LengthMismatch { channel: usize, expected: u64, got: u64 },
    /// 该文件用了尚未解析的内部结构，明确拒绝而不是产出可疑文件。
    Unsupported(String),
    /// IO 错误。
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::BadMagic => write!(f, "不是 JCH 文件（缺少 GTAP 魔数）"),
            Error::Truncated { need, got } => {
                write!(f, "文件被截断：至少需要 {need} 字节，实际 {got} 字节")
            }
            Error::BadChannelCount(n) => write!(f, "通道数异常：{n}"),
            Error::BadDimensions { width, height } => {
                write!(f, "图像尺寸异常：{width}x{height}")
            }
            Error::BadSegmentTable { index } => write!(f, "段表第 {index} 项越界或非单调"),
            Error::StreamNotFound { channel, window } => {
                write!(f, "通道 {channel} 在前 {window} 字节内未找到编码流起点")
            }
            Error::LengthMismatch {
                channel,
                expected,
                got,
            } => write!(f, "通道 {channel} 解码长度不符：应为 {expected}，实得 {got}"),
            Error::Io(msg) => write!(f, "IO 错误：{msg}"),
            Error::Unsupported(msg) => write!(f, "暂不支持：{msg}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// 一份已解码的 JCH 文档。
pub struct Jch {
    pub header: Header,
    pub planes: Vec<Plane>,
    /// 每条通道的编码流起点（相对文件），便于写回时定位。
    pub stream_starts: Vec<usize>,
    /// **文件内嵌**的套色颜色（按通道序，读不到为 None）。
    ///
    /// 颜色存在每通道 128B 描述区第 4 个字里（`0x01RRGGBB`），
    /// 不是猜的、也不用色卡 —— 打开什么稿子就显示它自己的颜色。
    pub colors: Vec<Option<[u8; 3]>>,
}

impl Jch {
    /// 从磁盘读取并解码。
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let data = std::fs::read(path).map_err(|e| Error::Io(e.to_string()))?;
        Self::from_bytes(&data)
    }

    /// 从内存字节解码。全通道都会被解出来。
    pub fn from_bytes(data: &[u8]) -> Result<Self> {
        let header = header::parse(data)?;
        let rowbytes = ((header.width as usize) + 7) / 8;
        let target = rowbytes as u64 * header.height as u64;

        let mut planes = Vec::with_capacity(header.channels as usize);
        let mut stream_starts = Vec::with_capacity(header.channels as usize);

        for (idx, seg) in header.segs.iter().skip(1).enumerate() {
            let start = rle::find_stream_start(
                data,
                seg.start,
                seg.end,
                rowbytes as u32,
                target,
                rle::DEFAULT_WINDOW,
                rle::DEFAULT_ROWS,
            )
            .ok_or(Error::StreamNotFound {
                channel: idx,
                window: rle::DEFAULT_WINDOW,
            })?;

            let raw = rle::decode(data, start, seg.end);
            if raw.len() as u64 != target {
                return Err(Error::LengthMismatch {
                    channel: idx,
                    expected: target,
                    got: raw.len() as u64,
                });
            }
            planes.push(Plane {
                width: header.width,
                height: header.height,
                rowbytes,
                data: raw,
            });
            stream_starts.push(start);
        }

        Ok(Jch {
            colors: header::channel_colors(data, &header),
            header,
            planes,
            stream_starts,
        })
    }

    /// 通道数。
    pub fn channel_count(&self) -> usize {
        self.planes.len()
    }

    /// 为每个通道建立缩小显示用的覆盖率金字塔。
    pub fn build_pyramids(&self, min_side: u32) -> Vec<PlanePyramid> {
        self.planes
            .iter()
            .map(|p| PlanePyramid::build(p, min_side))
            .collect()
    }

    /// 任意通道按位取值（bit = 1 表示该版有墨）。
    pub fn ink(&self, channel: usize, x: u32, y: u32) -> bool {
        self.planes
            .get(channel)
            .map(|p| p.get(x, y))
            .unwrap_or(false)
    }
}
