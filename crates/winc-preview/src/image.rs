//! 图片预览：PNG、JPEG、GIF、WebP、BMP、ICO/CUR 解码为 RGBA，按窗口大小缩放显示；SVG 由
//! [`crate::svg`] 按显示大小现场绘制。
//!
//! 解码在后台线程进行，标签先打开。很大的图先缩到长边不超过 `KEEP_MAX`（2560 像素）再保留：
//! 一张 4000×3000 的照片按 RGBA8 原样保留要 48 MB，缩小后约 20 MB。PNG 边解码边缩小；macOS
//! 上要缩小的 JPEG 由 `ImageIO` 按目标大小解码（见 `image/imageio.rs`）。
//! 复制到剪贴板时按原图解码全部像素（[`load_full`]）。

use std::path::Path;
use std::sync::Arc;

use crate::svg::Drawing;

pub(crate) use winc_image::{FULL, KEEP_MAX, PIXELS_MAX, decode, kept_size, resample, sniff};
#[cfg(test)]
pub(crate) use winc_image::shrink_webp;
pub use winc_image::{Pixels, decode_bytes, inflate_zlib, resize, size_label};

mod animation;
pub use animation::Gif;

/// 允许读取的图片文件大小上限（字节，256 MiB），超过时拒绝读取。
pub const FILE_MAX: u64 = 256 << 20;
/// 允许解码的 `data:image/...` 内联图片最大字节数（20 MiB）。
const DATA_URL_MAX: usize = 20 << 20;

/// 返回 `url` 是否为语法有效的 `data:image/...` 内联图片地址（不区分大小写）。
pub fn is_data_url(url: &str) -> bool {
    parse_data_url_meta(url).is_some()
}

/// 解码 `data:image/...` 内联图片，返回 `(是否为 SVG, 原始字节)`；格式不合法或超过 20 MiB
/// 时返回 `None`。
pub fn decode_data_url(url: &str) -> Option<(bool, Vec<u8>)> {
    let (is_svg, is_base64, payload) = parse_data_url_meta(url)?;
    let max_encoded = if is_base64 {
        DATA_URL_MAX * 2
    } else {
        DATA_URL_MAX * 3
    };
    if payload.len() > max_encoded {
        return None;
    }
    let bytes = if is_base64 {
        crate::svg::syntax::base64(payload)?
    } else {
        crate::svg::syntax::percent_decode(payload)
    };
    (bytes.len() <= DATA_URL_MAX && !bytes.is_empty()).then_some((is_svg, bytes))
}

/// 解析 `data:image/...` 的头部与负载，返回 `(是否为 image/svg+xml, 是否 base64, 负载切片)`。
fn parse_data_url_meta(url: &str) -> Option<(bool, bool, &str)> {
    let rest = url
        .get(..5)
        .filter(|prefix| prefix.eq_ignore_ascii_case("data:"))
        .and_then(|_| url.get(5..))?;
    let (meta, payload) = rest.split_once(',')?;
    let mut parts = meta.split(';');
    let media = parts.next()?.trim();
    if !media
        .get(..6)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("image/"))
    {
        return None;
    }
    let is_svg = media.eq_ignore_ascii_case("image/svg+xml");
    let is_base64 = parts.any(|p| p.trim().eq_ignore_ascii_case("base64"));
    Some((is_svg, is_base64, payload))
}
/// 图片内容：位图像素，或 SVG 图形（按显示大小现场绘制，任意缩放都保持清晰）。
#[derive(Debug, Clone)]
pub enum Source {
    /// 位图，已解码成 RGBA8。
    Raster(Pixels),
    /// SVG 图形，按显示大小临时绘制。
    Vector(Arc<Drawing>),
}

/// 一张用于预览的图片。
#[derive(Debug, Clone)]
pub struct Picture {
    /// 原图宽度（像素），状态栏显示；SVG 取 SVG 声明的大小。
    pub width: u32,
    /// 原图高度（像素）。
    pub height: u32,
    /// 格式名，例如 `PNG`、`JPEG`、`SVG`。
    pub format: &'static str,
    /// 文件大小（字节）。
    pub file_size: u64,
    /// 图片内容：位图或 SVG 图形。
    pub source: Source,
    /// 是否含透明像素；为 `true` 时绘制在棋盘格上。
    pub transparent: bool,
    /// 每个逻辑像素对应的像素数（见 [`density`]）。
    pub density: u32,
}

impl Picture {
    /// 渲染为 `width` × `height` 像素的位图。
    ///
    /// 位图缩小幅度不足一半时用 Catmull-Rom 滤波，其余情况同 [`resize`]。
    pub fn render(&self, width: u32, height: u32) -> Pixels {
        match &self.source {
            Source::Raster(pixels) => resample::downscaled(pixels, width, height)
                .unwrap_or_else(|| resize(pixels, width, height)),
            Source::Vector(drawing) => drawing.render(width, height),
        }
    }

    /// 返回 SVG 中未能绘制的内容的名称（如文字、滤镜，用于状态栏提示）；位图返回空切片。
    pub fn missing(&self) -> &[&'static str] {
        match &self.source {
            Source::Vector(drawing) => &drawing.missing,
            Source::Raster(_) => &[],
        }
    }
}

/// 是否按扩展名识别为可直接预览的图片。
///
/// SVG 是文本，仍按文本打开，见 [`is_svg`]。
pub fn is_image(path: &Path) -> bool {
    format_of(path).is_some()
}

/// 是否为 SVG 文件（按扩展名判断）；SVG 按文本打开，可切换到预览。
pub fn is_svg(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

fn format_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" | "apng" => "PNG",
        "jpg" | "jpeg" | "jpe" | "jfif" => "JPEG",
        "gif" => "GIF",
        "webp" => "WebP",
        "bmp" | "dib" => "BMP",
        "ico" => "ICO",
        "cur" => "CUR",
        _ => return None,
    })
}

/// 读取并解码一张图片。
///
/// 长边超过 `KEEP_MAX`（2560 像素）的图会被缩小，但 `width`、`height` 仍是原图的大小。
///
/// # Errors
///
/// 格式不支持、文件无法读取、不是普通文件、超过 `FILE_MAX`（256 MiB）或解码失败时返回原因。
pub fn load(path: &Path) -> Result<Picture, String> {
    let (format, bytes, file_size) = read(path)?;
    file_picture(path, format, &bytes, file_size)
}

/// 读取图片标签的首帧，多帧 GIF 在开始播放时再从原路径读取。
///
/// # Errors
///
/// 文件读取或首帧解码失败时返回与 [`load`] 相同的错误。
pub fn load_tab(path: &Path) -> Result<(Picture, Option<Gif>), String> {
    let (format, bytes, file_size) = read(path)?;
    let picture = file_picture(path, format, &bytes, file_size)?;
    let gif = if format == "GIF" && animation::animated(&bytes) {
        Some(Gif::new(path, &picture))
    } else {
        None
    };
    Ok((picture, gif))
}

/// 解码磁盘图片并记录原图尺寸和像素密度。
///
/// # Errors
///
/// 图片无法解码时返回错误说明。
fn file_picture(
    path: &Path,
    format: &'static str,
    bytes: &[u8],
    file_size: u64,
) -> Result<Picture, String> {
    let (pixels, (width, height)) = decode(format, bytes, KEEP_MAX)
        .map_err(|e| winc_i18n::t!("preview-image-decode-failed", error = e.to_string()))?;
    // 在缩小后的像素上检查透明度，需要检查的像素少得多。
    let transparent = format != "JPEG" && pixels.rgba.as_chunks::<4>().0.iter().any(|p| p[3] < 255);
    Ok(Picture {
        width,
        height,
        format,
        file_size,
        source: Source::Raster(pixels),
        transparent,
        density: density(Some(path), bytes),
    })
}

/// 读取并解码一张图片的全部像素，不缩小，用于复制到剪贴板。应在后台线程调用。
///
/// 像素数的上限与 [`load`] 相同（`PIXELS_MAX`），解码结果最多约 400 MB。
///
/// # Errors
///
/// 同 [`load`]。
pub fn load_full(path: &Path) -> Result<Pixels, String> {
    let (format, bytes, _) = read(path)?;
    decode(format, &bytes, FULL)
        .map(|(pixels, _)| pixels)
        .map_err(|e| winc_i18n::t!("preview-image-decode-failed", error = e.to_string()))
}

/// 读取图片文件 `path`，返回按内容识别的格式、文件内容和文件大小（字节）。
fn read(path: &Path) -> Result<(&'static str, Vec<u8>, u64), String> {
    let named = format_of(path).ok_or(winc_i18n::t!("preview-image-format-unsupported"))?;
    let metadata = winc_backend::fs::metadata(path).map_err(|e| e.to_string())?;
    // 管道、设备文件即使有图片扩展名也不能读取：读取没有终点，会使后台线程一直阻塞。
    if !metadata.is_file() {
        return Err(winc_i18n::t!("preview-image-not-regular-file").to_owned());
    }
    if metadata.len > FILE_MAX {
        return Err(winc_i18n::t!("preview-image-too-large").to_owned());
    }
    let bytes = winc_backend::fs::read(path).map_err(|e| e.to_string())?;
    // 扩展名与内容不符（`.png` 实为 JPEG）时，以内容识别的格式为准。
    Ok((sniff(&bytes).unwrap_or(named), bytes, metadata.len))
}

/// 返回图片的像素密度：每个逻辑像素对应的像素数。
///
/// 主名以 `@2x`、`@3x` 结尾时取 2、3；否则按 PNG 的 `pHYs`：约 144 dpi 为 2，
/// 约 216 dpi 为 3，其余为 1。
pub fn density(path: Option<&Path>, bytes: &[u8]) -> u32 {
    let stem = path.and_then(|p| p.file_stem()).and_then(|s| s.to_str());
    for (suffix, n) in [("@2x", 2), ("@3x", 3)] {
        if stem.is_some_and(|s| s.ends_with(suffix)) {
            return n;
        }
    }
    match png_dpi(bytes) {
        Some(140..=150) => 2,
        Some(210..=222) => 3,
        _ => 1,
    }
}

/// 返回 PNG 的 `pHYs` 中的横向分辨率（dpi）；不是 PNG、没有 `pHYs` 或单位不是米时为 `None`。
///
/// `pHYs` 位于图像数据之前，读到 `IDAT` 时停止。
fn png_dpi(bytes: &[u8]) -> Option<u32> {
    let mut at = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n").map(|_| 8)?;
    while let Some(head) = bytes.get(at..at + 8) {
        let len = u32::from_be_bytes(head[..4].try_into().ok()?) as usize;
        let kind = &head[4..8];
        if kind == b"IDAT" {
            return None;
        }
        if kind == b"pHYs" {
            let data = bytes.get(at + 8..at + 8 + 9)?;
            let ppm = u32::from_be_bytes(data[..4].try_into().ok()?);
            return (data[8] == 1).then(|| (ppm as f64 * 0.0254).round() as u32);
        }
        at = at.checked_add(12 + len)?;
    }
    None
}

/// 按内容识别格式并解码内存中的一张图片 `bytes`（docx 等文档包中的图片）。
///
/// 与 [`load`] 相同，长边超过 `KEEP_MAX` 的图会被缩小。
///
/// # Errors
///
/// 无法识别格式或解码失败时返回原因。
pub fn load_bytes(bytes: &[u8]) -> Result<Picture, String> {
    let format = sniff(bytes).ok_or(winc_i18n::t!("preview-image-format-unknown"))?;
    let (pixels, (width, height)) = decode(format, bytes, KEEP_MAX)
        .map_err(|e| winc_i18n::t!("preview-image-decode-failed", error = e.to_string()))?;
    let transparent = format != "JPEG" && pixels.rgba.as_chunks::<4>().0.iter().any(|p| p[3] < 255);
    Ok(Picture {
        width,
        height,
        format,
        file_size: bytes.len() as u64,
        source: Source::Raster(pixels),
        transparent,
        density: density(None, bytes),
    })
}

/// 按内容识别格式并解码一张图片，供 SVG 中内嵌的位图使用。
///
/// # Errors
///
/// 无法识别格式或解码失败时返回原因。
#[cfg(test)]
mod tests;
