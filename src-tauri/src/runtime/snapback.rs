//! Reference-image editing helpers for Ideogram 4.6 style edits: the output size
//! that matches a reference image, and "snapback", which restores the pixels an
//! edit did not change from the reference.
//!
//! Snapback follows `diff_snapback` in ideogram-oss/ideogram4.6
//! (`src/ideogram4/snapback.py`, Apache-2.0): pixels that differ little from the
//! reference after a blur are taken from the reference, the changed region is
//! feathered into it, and the output's colour is shifted in Lab space so that a
//! ring around the changed region matches the reference.

use crate::error::{AppError, AppResult};
use image::imageops::FilterType;
use image::{ImageBuffer, Rgb, RgbImage};
use std::path::Path;

const CHANGE_THRESHOLD: f32 = 15.0;
const BLUR: f32 = 8.0;
const FEATHER: f32 = 60.0;

/// Output size for an edit of a `w`×`h` reference: the reference size, scaled down
/// to at most 4096×4096 pixels and snapped to multiples of 16 (each side 256..8192).
pub fn size_for_reference(w: u32, h: u32) -> (u32, u32) {
    let scale = (4096.0 * 4096.0 / (w as f64 * h as f64)).sqrt().min(1.0);
    let snap = |v: u32| ((((v as f64 * scale) as u32) / 16) * 16).clamp(256, 8192);
    (snap(w), snap(h))
}

pub fn image_size(path: &Path) -> AppResult<(u32, u32)> {
    image::image_dimensions(path).map_err(|e| AppError::msg(format!("Cannot read image {}: {e}", path.display())))
}

fn load_rgb(path: &Path) -> AppResult<RgbImage> {
    Ok(image::open(path).map_err(|e| AppError::msg(format!("Cannot read image {}: {e}", path.display())))?.to_rgb8())
}

/// Bring a generated edit back to the reference's exact size and, with `snapback`,
/// restore the pixels the edit did not change. Rewrites `output` as PNG.
pub fn finish_edit(output: &Path, reference: &Path, snapback: bool) -> AppResult<()> {
    let reference = load_rgb(reference)?;
    let mut out = load_rgb(output)?;
    if out.dimensions() != reference.dimensions() {
        out = image::imageops::resize(&out, reference.width(), reference.height(), FilterType::CatmullRom);
    }
    if snapback {
        out = diff_snapback(&out, &reference);
    }
    out.save_with_format(output, image::ImageFormat::Png).map_err(|e| AppError::msg(format!("Cannot save {}: {e}", output.display())))
}

/// Restore the pixels of `out` that the edit did not change from `reference` (same size).
pub fn diff_snapback(out: &RgbImage, reference: &RgbImage) -> RgbImage {
    let (w, h) = out.dimensions();
    let (wu, hu) = (w as usize, h as usize);
    let n = wu * hu;
    let o: Vec<f32> = out.as_raw().iter().map(|&v| v as f32).collect();
    let r: Vec<f32> = reference.as_raw().iter().map(|&v| v as f32).collect();

    let mut d: Vec<f32> = (0..n).map(|i| ((o[3 * i] - r[3 * i]).abs() + (o[3 * i + 1] - r[3 * i + 1]).abs() + (o[3 * i + 2] - r[3 * i + 2]).abs()) / 3.0).collect();
    gaussian_blur(&mut d, wu, hu, BLUR);
    let core: Vec<bool> = d.iter().map(|&v| v >= CHANGE_THRESHOLD).collect();

    let dist = distance_to_core(&core, wu, hu);
    let alpha: Vec<f32> = dist
        .iter()
        .map(|&dd| {
            let a = (1.0 - dd / FEATHER).clamp(0.0, 1.0);
            a * a * (3.0 - 2.0 * a)
        })
        .collect();

    // Shade match: shift the output in Lab so the ring around the change matches the reference.
    let mut o = o;
    let ring: Vec<usize> = (0..n).filter(|&i| !core[i] && dist[i] <= FEATHER).collect();
    if core.iter().any(|&c| c) && ring.len() > 50 {
        let lab_o: Vec<[f32; 3]> = (0..n).map(|i| rgb_to_lab([o[3 * i], o[3 * i + 1], o[3 * i + 2]])).collect();
        let mut shift = [0f64; 3];
        for &i in &ring {
            let lr = rgb_to_lab([r[3 * i], r[3 * i + 1], r[3 * i + 2]]);
            for c in 0..3 {
                shift[c] += (lr[c] - lab_o[i][c]) as f64;
            }
        }
        let shift = shift.map(|s| (s / ring.len() as f64) as f32);
        for (i, lab) in lab_o.iter().enumerate() {
            let rgb = lab_to_rgb([lab[0] + shift[0], lab[1] + shift[1], lab[2] + shift[2]]);
            o[3 * i..3 * i + 3].copy_from_slice(&rgb);
        }
    }

    let mut res = Vec::with_capacity(3 * n);
    for i in 0..n {
        let a = alpha[i];
        for c in 0..3 {
            res.push((r[3 * i + c] * (1.0 - a) + o[3 * i + c] * a).clamp(0.0, 255.0) as u8);
        }
    }
    ImageBuffer::<Rgb<u8>, _>::from_raw(w, h, res).expect("buffer size matches")
}

/// Separable Gaussian blur with reflected borders (OpenCV's default).
fn gaussian_blur(v: &mut [f32], w: usize, h: usize, sigma: f32) {
    let radius = (sigma * 3.0).ceil() as isize;
    let kernel: Vec<f32> = (-radius..=radius).map(|x| (-((x * x) as f32) / (2.0 * sigma * sigma)).exp()).collect();
    let sum: f32 = kernel.iter().sum();
    let kernel: Vec<f32> = kernel.iter().map(|k| k / sum).collect();
    let reflect = |i: isize, len: usize| -> usize {
        let len = len as isize;
        if len == 1 {
            return 0;
        }
        let mut i = i;
        while i < 0 || i >= len {
            i = if i < 0 { -i } else { 2 * (len - 1) - i };
        }
        i as usize
    };
    let mut tmp = vec![0f32; v.len()];
    for y in 0..h {
        for x in 0..w {
            let mut s = 0.0;
            for (k, kv) in kernel.iter().enumerate() {
                s += kv * v[y * w + reflect(x as isize + k as isize - radius, w)];
            }
            tmp[y * w + x] = s;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let mut s = 0.0;
            for (k, kv) in kernel.iter().enumerate() {
                s += kv * tmp[reflect(y as isize + k as isize - radius, h) * w + x];
            }
            v[y * w + x] = s;
        }
    }
}

/// Euclidean distance from each pixel to the nearest `core` pixel (0 inside the core),
/// by Felzenszwalb–Huttenlocher's linear-time transform.
fn distance_to_core(core: &[bool], w: usize, h: usize) -> Vec<f32> {
    const INF: f32 = 1e20;
    let mut f: Vec<f32> = core.iter().map(|&c| if c { 0.0 } else { INF }).collect();
    let mut line = Vec::new();
    for x in 0..w {
        line.clear();
        line.extend((0..h).map(|y| f[y * w + x]));
        let d = edt_1d(&line);
        for y in 0..h {
            f[y * w + x] = d[y];
        }
    }
    for y in 0..h {
        let d = edt_1d(&f[y * w..(y + 1) * w]);
        f[y * w..(y + 1) * w].copy_from_slice(&d);
    }
    f.iter().map(|v| v.sqrt()).collect()
}

fn edt_1d(f: &[f32]) -> Vec<f32> {
    let n = f.len();
    let mut d = vec![0f32; n];
    let mut v = vec![0usize; n];
    let mut z = vec![0f32; n + 1];
    let mut k = 0usize;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    let inter = |q: usize, p: usize| ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2.0 * q as f32 - 2.0 * p as f32);
    for q in 1..n {
        let mut s = inter(q, v[k]);
        while s <= z[k] {
            k -= 1;
            s = inter(q, v[k]);
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f32::INFINITY;
    }
    k = 0;
    for (q, dq) in d.iter_mut().enumerate() {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let diff = q as f32 - v[k] as f32;
        *dq = diff * diff + f[v[k]];
    }
    d
}

// sRGB <-> CIE Lab (D65), as OpenCV's COLOR_RGB2Lab on float images.
const XN: f32 = 0.950456;
const ZN: f32 = 1.088754;

fn rgb_to_lab(rgb: [f32; 3]) -> [f32; 3] {
    let lin = |c: f32| {
        let c = c / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (lin(rgb[0]), lin(rgb[1]), lin(rgb[2]));
    let x = (0.412453 * r + 0.357580 * g + 0.180423 * b) / XN;
    let y = 0.212671 * r + 0.715160 * g + 0.072169 * b;
    let z = (0.019334 * r + 0.119193 * g + 0.950227 * b) / ZN;
    let f = |t: f32| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    let l = if y > 0.008856 { 116.0 * fy - 16.0 } else { 903.3 * y };
    [l, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn lab_to_rgb(lab: [f32; 3]) -> [f32; 3] {
    let fy = (lab[0] + 16.0) / 116.0;
    let fx = fy + lab[1] / 500.0;
    let fz = fy - lab[2] / 200.0;
    let finv = |t: f32| if t > 0.206893 { t * t * t } else { (t - 16.0 / 116.0) / 7.787 };
    let x = finv(fx) * XN;
    let y = if lab[0] > 903.3 * 0.008856 { fy * fy * fy } else { lab[0] / 903.3 };
    let z = finv(fz) * ZN;
    let r = 3.240479 * x - 1.53715 * y - 0.498535 * z;
    let g = -0.969256 * x + 1.875992 * y + 0.041556 * z;
    let b = 0.055648 * x - 0.204043 * y + 1.057311 * z;
    let gamma = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        let v = if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        (v * 255.0).round()
    };
    [gamma(r), gamma(g), gamma(b)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_sizes() {
        assert_eq!(size_for_reference(1024, 1024), (1024, 1024));
        assert_eq!(size_for_reference(1023, 777), (1008, 768));
        assert_eq!(size_for_reference(8000, 6000), (4720, 3536));
        assert_eq!(size_for_reference(100, 100), (256, 256));
    }

    #[test]
    fn lab_round_trip() {
        for rgb in [[0.0, 0.0, 0.0], [255.0, 255.0, 255.0], [200.0, 30.0, 90.0], [12.0, 140.0, 250.0]] {
            let back = lab_to_rgb(rgb_to_lab(rgb));
            for c in 0..3 {
                assert!((back[c] - rgb[c]).abs() <= 1.0, "{rgb:?} -> {back:?}");
            }
        }
    }

    #[test]
    fn distance_transform() {
        let mut core = vec![false; 25];
        core[12] = true; // center of 5x5
        let d = distance_to_core(&core, 5, 5);
        assert_eq!(d[12], 0.0);
        assert!((d[0] - 8f32.sqrt()).abs() < 1e-4);
        assert!((d[2] - 2.0).abs() < 1e-4);
        // No core at all: everything is far away.
        assert!(distance_to_core(&[false; 4], 2, 2).iter().all(|&v| v > 1e6));
    }

    #[test]
    fn snapback_keeps_unchanged_pixels() {
        let (w, h) = (200, 200);
        let reference = RgbImage::from_fn(w, h, |x, y| Rgb([(x % 256) as u8, (y % 256) as u8, 128]));
        // The edit repaints a square in the middle and adds slight noise everywhere else.
        let out = RgbImage::from_fn(w, h, |x, y| {
            if (80..120).contains(&x) && (80..120).contains(&y) {
                Rgb([255, 0, 0])
            } else {
                let p = reference.get_pixel(x, y).0;
                Rgb([p[0].saturating_add(3), p[1], p[2]])
            }
        });
        let res = diff_snapback(&out, &reference);
        // Far from the edit: the reference pixel exactly.
        assert_eq!(res.get_pixel(5, 5), reference.get_pixel(5, 5));
        // Inside the edit: the new content (shade-matched, so only roughly).
        let p = res.get_pixel(100, 100).0;
        assert!(p[0] > 200 && p[1] < 60, "{p:?}");
    }
}
