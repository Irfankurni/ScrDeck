use crate::encoder::{ActiveEncoder, EncodedFrame};
use scrap::{Capturer, Display};
use std::io::ErrorKind;
use std::thread;
use std::time::Duration;

enum CaptureBackend {
    Scrap {
        capturer: Capturer,
        last_frame_buf: Vec<u8>,
        last_stride: usize,
    },
    #[cfg(target_os = "linux")]
    Wayland {
        capturer: crate::wayland_capture::WaylandCapturer,
        frame_buf: Vec<u8>,
        frame_is_nv12: bool,
    },
}

pub struct ScreenStreamer {
    backend: CaptureBackend,
    encoder: ActiveEncoder,
    target_width: usize,
    target_height: usize,
    src_width: usize,
    src_height: usize,
    has_initial_frame: bool,
}

impl ScreenStreamer {
    pub fn new(
        max_width: usize,
        max_height: usize,
        target_fps: u32,
        bitrate_kbps: u32,
        prefer_secondary: bool,
    ) -> Result<Self, String> {
        let (backend, src_width, src_height) = Self::init_backend(prefer_secondary)?;

        let (target_width, target_height) =
            compute_target_dimensions(src_width, src_height, max_width, max_height);

        let encoder = ActiveEncoder::new(
            src_width,
            src_height,
            target_width,
            target_height,
            target_fps,
            bitrate_kbps,
        )?;

        #[cfg(target_os = "linux")]
        if encoder.prefers_nv12() {
            if let CaptureBackend::Wayland { ref capturer, .. } = backend {
                capturer.set_nv12_target(target_width, target_height);
            }
        }

        Ok(Self {
            backend,
            encoder,
            target_width,
            target_height,
            src_width,
            src_height,
            has_initial_frame: false,
        })
    }

    pub fn width(&self) -> u32 {
        self.target_width as u32
    }

    pub fn height(&self) -> u32 {
        self.target_height as u32
    }

    pub fn encoder_name(&self) -> &'static str {
        self.encoder.name()
    }

    pub fn reconfigure(&mut self, target_fps: u32, bitrate_kbps: u32) -> Result<(), String> {
        self.encoder.reconfigure(target_fps, bitrate_kbps)
    }

    fn init_backend(prefer_secondary: bool) -> Result<(CaptureBackend, usize, usize), String> {
        #[cfg(target_os = "linux")]
        if crate::wayland_capture::is_wayland_session() {
            let wl = crate::wayland_capture::WaylandCapturer::new(prefer_secondary).map_err(|e| {
                format!(
                    "Wayland screen capture unavailable: {e}. \
                     (Hint: XWayland `scrap` captures only black screens under Wayland; \
                     use a compositor supporting ext-image-copy-capture-v1 such as COSMIC/wlroots, or switch to X11.)"
                )
            })?;
            let w = wl.width();
            let h = wl.height();
            return Ok((
                CaptureBackend::Wayland {
                    capturer: wl,
                    frame_buf: Vec::with_capacity(w * h * 4),
                    frame_is_nv12: false,
                },
                w,
                h,
            ));
        }

        let display = if prefer_secondary {
            let mut all = Display::all()
                .map_err(|e| Self::format_capture_error("enumerate displays", &e))?;
            if all.len() > 1 {
                all.swap_remove(1)
            } else {
                tracing::warn!(
                    "Extend mode requested, but only {} display detected; capturing primary display",
                    all.len()
                );
                Display::primary()
                    .map_err(|e| Self::format_capture_error("get primary display", &e))?
            }
        } else {
            Display::primary()
                .map_err(|e| Self::format_capture_error("get primary display", &e))?
        };

        let src_width = display.width();
        let src_height = display.height();

        let capturer = Capturer::new(display)
            .map_err(|e| Self::format_capture_error("initialize screen capturer", &e))?;

        Ok((
            CaptureBackend::Scrap {
                capturer,
                last_frame_buf: Vec::new(),
                last_stride: src_width * 4,
            },
            src_width,
            src_height,
        ))
    }

    fn format_capture_error(action: &str, err: &dyn std::fmt::Display) -> String {
        #[cfg(target_os = "linux")]
        {
            let is_wayland = std::env::var("XDG_SESSION_TYPE")
                .map(|v| v.eq_ignore_ascii_case("wayland"))
                .unwrap_or(false)
                || std::env::var_os("WAYLAND_DISPLAY").is_some();
            if is_wayland {
                return format!(
                    "Failed to {action}: {err}. Wayland session detected — the current `scrap` capture backend requires an X11 session (or XWayland)."
                );
            }
        }
        format!("Failed to {action}: {err}")
    }

    pub fn capture_and_encode(
        &mut self,
        force_keyframe: bool,
        timestamp_ms: u64,
    ) -> Result<EncodedFrame<'_>, String> {
        let capture_res: Result<(), std::io::Error> = match &mut self.backend {
            CaptureBackend::Scrap {
                capturer,
                last_frame_buf,
                last_stride,
            } => match capturer.frame() {
                Ok(frame) => {
                    let src_h = self.src_height;
                    if src_h == 0 || frame.len() < src_h * 4 {
                        return Ok(EncodedFrame {
                            data: &[],
                            is_keyframe: false,
                        });
                    }
                    *last_stride = frame.len() / src_h;
                    last_frame_buf.resize(frame.len(), 0);
                    last_frame_buf.copy_from_slice(&frame);
                    self.has_initial_frame = true;
                    Ok(())
                }
                Err(e) => Err(e),
            },
            #[cfg(target_os = "linux")]
            CaptureBackend::Wayland {
                capturer,
                frame_buf,
                frame_is_nv12,
            } => match capturer.read_frame_auto(frame_buf) {
                Ok((src_w, src_h, is_nv12)) => {
                    self.src_width = src_w;
                    self.src_height = src_h;
                    *frame_is_nv12 = is_nv12;
                    let expected = if is_nv12 {
                        self.target_width * self.target_height * 3 / 2
                    } else {
                        src_w * src_h * 4
                    };
                    if src_h == 0 || frame_buf.len() < expected {
                        return Ok(EncodedFrame {
                            data: &[],
                            is_keyframe: false,
                        });
                    }
                    self.has_initial_frame = true;
                    Ok(())
                }
                Err(e) => Err(e),
            },
        };

        match capture_res {
            Ok(()) => {}
            Err(ref e) if e.kind() == ErrorKind::WouldBlock => {
                if !self.has_initial_frame {
                    thread::sleep(Duration::from_millis(2));
                    return Ok(EncodedFrame {
                        data: &[],
                        is_keyframe: false,
                    });
                }
                // Re-submit cached NV12 frame with zero pixel conversion to lock 60 FPS
                return self.encoder.encode_repeat(force_keyframe, timestamp_ms);
            }
            Err(e) => {
                thread::sleep(Duration::from_millis(5));
                return Err(format!("Screen capture error: {e}"));
            }
        }

        #[cfg(target_os = "linux")]
        if let CaptureBackend::Wayland {
            frame_buf,
            frame_is_nv12,
            capturer,
        } = &self.backend
        {
            if *frame_is_nv12 {
                if self.encoder.prefers_nv12() {
                    return self.encoder.encode_nv12(frame_buf);
                }
                capturer.set_nv12_target(0, 0);
                return self.encoder.encode_repeat(force_keyframe, timestamp_ms);
            }
        }

        let (bgra, stride): (&[u8], usize) = match &self.backend {
            CaptureBackend::Scrap {
                last_frame_buf,
                last_stride,
                ..
            } => (last_frame_buf.as_slice(), *last_stride),
            #[cfg(target_os = "linux")]
            CaptureBackend::Wayland { frame_buf, .. } => (frame_buf.as_slice(), self.src_width * 4),
        };

        self.encoder.encode_bgra(
            bgra,
            stride,
            self.src_width,
            self.src_height,
            force_keyframe,
            timestamp_ms,
        )
    }
}

/// Computes an aspect-preserving target resolution capped at `max_width x max_height`
/// (aligned to source orientation) with even dimensions required by H.264 YUV420p.
pub fn compute_target_dimensions(
    src_w: usize,
    src_h: usize,
    max_w: usize,
    max_h: usize,
) -> (usize, usize) {
    if src_w < 2 || src_h < 2 {
        return (max_w.max(2) & !1, max_h.max(2) & !1);
    }
    let (bound_w, bound_h) = if (src_w >= src_h) != (max_w >= max_h) {
        (max_h, max_w)
    } else {
        (max_w, max_h)
    };
    let (dst_w, dst_h) = if src_w <= bound_w && src_h <= bound_h {
        (src_w, src_h)
    } else {
        let scale_w = bound_w as f64 / src_w as f64;
        let scale_h = bound_h as f64 / src_h as f64;
        let scale = scale_w.min(scale_h);
        (
            ((src_w as f64 * scale).round() as usize).max(2),
            ((src_h as f64 * scale).round() as usize).max(2),
        )
    };
    ((dst_w & !1).max(2), (dst_h & !1).max(2))
}

#[inline(always)]
fn rgb_to_y(r: i32, g: i32, b: i32) -> u8 {
    (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16) as u8
}

#[inline(always)]
fn unpack_rgb<const IS_RGBA: bool>(px: &[u8]) -> (i32, i32, i32) {
    if IS_RGBA {
        (px[0] as i32, px[1] as i32, px[2] as i32)
    } else {
        (px[2] as i32, px[1] as i32, px[0] as i32)
    }
}

pub fn compute_x_offsets(src_w: usize, dst_w: usize) -> Vec<usize> {
    if src_w != dst_w && dst_w > 0 {
        (0..dst_w).map(|dx| ((dx * src_w) / dst_w) * 4).collect()
    } else {
        Vec::new()
    }
}

/// Converts BGRA framebuffer to semi-planar NV12 (Y plane + interleaved UV plane).
/// Uses a zero-bounds-check slice fast path when source and destination dimensions match.
#[allow(clippy::too_many_arguments)]
pub fn bgra_to_nv12(
    bgra: &[u8],
    stride: usize,
    src_w: usize,
    src_h: usize,
    nv12_buf: &mut [u8],
    dst_w: usize,
    dst_h: usize,
    x_offsets: &[usize],
) {
    packed_to_nv12::<false>(bgra, stride, src_w, src_h, nv12_buf, dst_w, dst_h, x_offsets);
}

/// Converts RGBA framebuffer to semi-planar NV12 (Y plane + interleaved UV plane).
#[allow(clippy::too_many_arguments)]
pub fn rgba_to_nv12(
    rgba: &[u8],
    stride: usize,
    src_w: usize,
    src_h: usize,
    nv12_buf: &mut [u8],
    dst_w: usize,
    dst_h: usize,
    x_offsets: &[usize],
) {
    packed_to_nv12::<true>(rgba, stride, src_w, src_h, nv12_buf, dst_w, dst_h, x_offsets);
}

#[allow(clippy::too_many_arguments)]
fn packed_to_nv12<const IS_RGBA: bool>(
    src: &[u8],
    stride: usize,
    src_w: usize,
    src_h: usize,
    nv12_buf: &mut [u8],
    dst_w: usize,
    dst_h: usize,
    x_offsets: &[usize],
) {
    let y_plane_size = dst_w * dst_h;
    let (y_plane, uv_plane) = nv12_buf.split_at_mut(y_plane_size);

    if src_w == dst_w && src_h == dst_h && stride >= dst_w * 4 {
        let row_bytes = dst_w * 4;
        for (dy_pair, (y_rows, uv_row)) in y_plane
            .chunks_exact_mut(dst_w * 2)
            .zip(uv_plane.chunks_exact_mut(dst_w))
            .enumerate()
        {
            let sy0 = dy_pair * 2;
            let row0_start = sy0 * stride;
            let row1_start = (sy0 + 1) * stride;
            if row1_start + row_bytes > src.len() {
                break;
            }
            let src0 = &src[row0_start..row0_start + row_bytes];
            let src1 = &src[row1_start..row1_start + row_bytes];
            let (y_row0, y_row1) = y_rows.split_at_mut(dst_w);

            for ((pair0, pair1), ((y0_pair, y1_pair), uv_pair)) in src0
                .chunks_exact(8)
                .zip(src1.chunks_exact(8))
                .zip(
                    y_row0
                        .chunks_exact_mut(2)
                        .zip(y_row1.chunks_exact_mut(2))
                        .zip(uv_row.chunks_exact_mut(2)),
                )
            {
                let (r00, g00, b00) = unpack_rgb::<IS_RGBA>(&pair0[0..4]);
                let (r01, g01, b01) = unpack_rgb::<IS_RGBA>(&pair0[4..8]);
                let (r10, g10, b10) = unpack_rgb::<IS_RGBA>(&pair1[0..4]);
                let (r11, g11, b11) = unpack_rgb::<IS_RGBA>(&pair1[4..8]);

                y0_pair[0] = rgb_to_y(r00, g00, b00);
                y0_pair[1] = rgb_to_y(r01, g01, b01);
                y1_pair[0] = rgb_to_y(r10, g10, b10);
                y1_pair[1] = rgb_to_y(r11, g11, b11);

                uv_pair[0] = (((-38 * r00 - 74 * g00 + 112 * b00 + 128) >> 8) + 128) as u8;
                uv_pair[1] = (((112 * r00 - 94 * g00 - 18 * b00 + 128) >> 8) + 128) as u8;
            }
        }
        return;
    }

    for dy_pair in 0..(dst_h / 2) {
        let dy0 = dy_pair * 2;
        let sy0 = (dy0 * src_h) / dst_h;
        let sy1 = ((dy0 + 1) * src_h) / dst_h;
        let row0 = sy0 * stride;
        let row1 = sy1 * stride;
        let y_row0 = dy0 * dst_w;
        let y_row1 = (dy0 + 1) * dst_w;
        let uv_row = dy_pair * dst_w;

        for (i, pair_off) in x_offsets.chunks_exact(2).enumerate() {
            let x0 = pair_off[0];
            let x1 = pair_off[1];
            let p00 = row0 + x0;
            let p01 = row0 + x1;
            let p10 = row1 + x0;
            let p11 = row1 + x1;

            if p11 + 3 >= src.len() || p01 + 3 >= src.len() {
                continue;
            }

            let (r00, g00, b00) = unpack_rgb::<IS_RGBA>(&src[p00..p00 + 4]);
            let (r01, g01, b01) = unpack_rgb::<IS_RGBA>(&src[p01..p01 + 4]);
            let (r10, g10, b10) = unpack_rgb::<IS_RGBA>(&src[p10..p10 + 4]);
            let (r11, g11, b11) = unpack_rgb::<IS_RGBA>(&src[p11..p11 + 4]);

            y_plane[y_row0 + i * 2] = rgb_to_y(r00, g00, b00);
            y_plane[y_row0 + i * 2 + 1] = rgb_to_y(r01, g01, b01);
            y_plane[y_row1 + i * 2] = rgb_to_y(r10, g10, b10);
            y_plane[y_row1 + i * 2 + 1] = rgb_to_y(r11, g11, b11);

            let uv_idx = uv_row + i * 2;
            uv_plane[uv_idx] = (((-38 * r00 - 74 * g00 + 112 * b00 + 128) >> 8) + 128) as u8;
            uv_plane[uv_idx + 1] = (((112 * r00 - 94 * g00 - 18 * b00 + 128) >> 8) + 128) as u8;
        }
    }
}

/// Converts BGRA framebuffer to planar YUV420p (I420). Uses a zero-bounds-check
/// slice fast path when source and destination dimensions match.
#[allow(clippy::too_many_arguments)]
pub fn bgra_to_yuv420(
    bgra: &[u8],
    stride: usize,
    src_w: usize,
    src_h: usize,
    yuv_buf: &mut [u8],
    dst_w: usize,
    dst_h: usize,
    x_offsets: &[usize],
) {
    let y_plane_size = dst_w * dst_h;
    let half_dst_w = dst_w / 2;
    let (y_plane, uv_planes) = yuv_buf.split_at_mut(y_plane_size);
    let (u_plane, v_plane) = uv_planes.split_at_mut(y_plane_size / 4);

    if src_w == dst_w && src_h == dst_h && stride >= dst_w * 4 {
        let row_bytes = dst_w * 4;
        for (dy_pair, ((y_rows, u_row), v_row)) in y_plane
            .chunks_exact_mut(dst_w * 2)
            .zip(u_plane.chunks_exact_mut(half_dst_w))
            .zip(v_plane.chunks_exact_mut(half_dst_w))
            .enumerate()
        {
            let sy0 = dy_pair * 2;
            let row0_start = sy0 * stride;
            let row1_start = (sy0 + 1) * stride;
            if row1_start + row_bytes > bgra.len() {
                break;
            }
            let src0 = &bgra[row0_start..row0_start + row_bytes];
            let src1 = &bgra[row1_start..row1_start + row_bytes];
            let (y_row0, y_row1) = y_rows.split_at_mut(dst_w);

            for (i, ((pair0, pair1), (y0_pair, y1_pair))) in src0
                .chunks_exact(8)
                .zip(src1.chunks_exact(8))
                .zip(y_row0.chunks_exact_mut(2).zip(y_row1.chunks_exact_mut(2)))
                .enumerate()
            {
                let b00 = pair0[0] as i32;
                let g00 = pair0[1] as i32;
                let r00 = pair0[2] as i32;
                let b01 = pair0[4] as i32;
                let g01 = pair0[5] as i32;
                let r01 = pair0[6] as i32;

                let b10 = pair1[0] as i32;
                let g10 = pair1[1] as i32;
                let r10 = pair1[2] as i32;
                let b11 = pair1[4] as i32;
                let g11 = pair1[5] as i32;
                let r11 = pair1[6] as i32;

                y0_pair[0] = rgb_to_y(r00, g00, b00);
                y0_pair[1] = rgb_to_y(r01, g01, b01);
                y1_pair[0] = rgb_to_y(r10, g10, b10);
                y1_pair[1] = rgb_to_y(r11, g11, b11);

                u_row[i] = (((-38 * r00 - 74 * g00 + 112 * b00 + 128) >> 8) + 128) as u8;
                v_row[i] = (((112 * r00 - 94 * g00 - 18 * b00 + 128) >> 8) + 128) as u8;
            }
        }
        return;
    }

    for dy_pair in 0..(dst_h / 2) {
        let dy0 = dy_pair * 2;
        let sy0 = (dy0 * src_h) / dst_h;
        let sy1 = ((dy0 + 1) * src_h) / dst_h;
        let row0 = sy0 * stride;
        let row1 = sy1 * stride;
        let y_row0 = dy0 * dst_w;
        let y_row1 = (dy0 + 1) * dst_w;
        let uv_row = dy_pair * half_dst_w;

        for (i, pair_off) in x_offsets.chunks_exact(2).enumerate() {
            let x0 = pair_off[0];
            let x1 = pair_off[1];
            let p00 = row0 + x0;
            let p01 = row0 + x1;
            let p10 = row1 + x0;
            let p11 = row1 + x1;

            if p11 + 2 >= bgra.len() || p01 + 2 >= bgra.len() {
                continue;
            }

            let b00 = bgra[p00] as i32;
            let g00 = bgra[p00 + 1] as i32;
            let r00 = bgra[p00 + 2] as i32;
            y_plane[y_row0 + i * 2] = rgb_to_y(r00, g00, b00);

            let b01 = bgra[p01] as i32;
            let g01 = bgra[p01 + 1] as i32;
            let r01 = bgra[p01 + 2] as i32;
            y_plane[y_row0 + i * 2 + 1] = rgb_to_y(r01, g01, b01);

            let b10 = bgra[p10] as i32;
            let g10 = bgra[p10 + 1] as i32;
            let r10 = bgra[p10 + 2] as i32;
            y_plane[y_row1 + i * 2] = rgb_to_y(r10, g10, b10);

            let b11 = bgra[p11] as i32;
            let g11 = bgra[p11 + 1] as i32;
            let r11 = bgra[p11 + 2] as i32;
            y_plane[y_row1 + i * 2 + 1] = rgb_to_y(r11, g11, b11);

            let uv_idx = uv_row + i;
            u_plane[uv_idx] = (((-38 * r00 - 74 * g00 + 112 * b00 + 128) >> 8) + 128) as u8;
            v_plane[uv_idx] = (((112 * r00 - 94 * g00 - 18 * b00 + 128) >> 8) + 128) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_target_dimensions_preserves_aspect_and_even() {
        assert_eq!(compute_target_dimensions(1920, 1080, 1920, 1080), (1920, 1080));
        assert_eq!(compute_target_dimensions(1920, 1080, 1080, 1920), (1920, 1080));
        assert_eq!(compute_target_dimensions(3840, 2160, 1920, 1080), (1920, 1080));
        assert_eq!(compute_target_dimensions(1366, 768, 1920, 1080), (1366, 768));
        assert_eq!(compute_target_dimensions(2560, 1600, 1920, 1080), (1728, 1080));
        assert_eq!(compute_target_dimensions(1365, 767, 1920, 1080), (1364, 766));
    }

    #[test]
    fn test_bgra_to_yuv420_fast_and_scaled_paths() {
        let w = 4usize;
        let h = 4usize;
        let bgra = vec![255u8; w * h * 4]; // white BGRA
        let mut yuv = vec![0u8; w * h * 3 / 2];

        // 1:1 path
        bgra_to_yuv420(&bgra, w * 4, w, h, &mut yuv, w, h, &[]);
        assert!(yuv[..w * h].iter().all(|&y| y == 235));
        assert!(yuv[w * h..].iter().all(|&uv| uv == 128));

        // Scaled path (4x4 -> 2x2)
        let mut yuv_scaled = vec![0u8; 2 * 2 * 3 / 2];
        let x_offsets = vec![0, 8];
        bgra_to_yuv420(&bgra, w * 4, w, h, &mut yuv_scaled, 2, 2, &x_offsets);
        assert!(yuv_scaled[..4].iter().all(|&y| y == 235));
        assert!(yuv_scaled[4..].iter().all(|&uv| uv == 128));
    }

    #[test]
    fn test_bgra_to_nv12_fast_and_scaled_paths() {
        let w = 4usize;
        let h = 4usize;
        let bgra = vec![255u8; w * h * 4];
        let mut nv12 = vec![0u8; w * h * 3 / 2];

        bgra_to_nv12(&bgra, w * 4, w, h, &mut nv12, w, h, &[]);
        assert!(nv12[..w * h].iter().all(|&y| y == 235));
        assert!(nv12[w * h..].iter().all(|&uv| uv == 128));

        let mut nv12_scaled = vec![0u8; 2 * 2 * 3 / 2];
        bgra_to_nv12(&bgra, w * 4, w, h, &mut nv12_scaled, 2, 2, &[0, 8]);
        assert!(nv12_scaled[..4].iter().all(|&y| y == 235));
        assert!(nv12_scaled[4..].iter().all(|&uv| uv == 128));

        // Pure red pixel check verifying BGR vs RGB channel ordering
        let mut blue_bgra = vec![0u8; w * h * 4];
        for px in blue_bgra.chunks_exact_mut(4) {
            px[0] = 255; // B
            px[3] = 255;
        }
        let mut nv12_b = vec![0u8; w * h * 3 / 2];
        let mut nv12_r = vec![0u8; w * h * 3 / 2];
        bgra_to_nv12(&blue_bgra, w * 4, w, h, &mut nv12_b, w, h, &[]);
        rgba_to_nv12(&blue_bgra, w * 4, w, h, &mut nv12_r, w, h, &[]);
        // Blue has Cb > 128, Red has Cr > 128
        assert!(nv12_b[w * h] > 128);
        assert!(nv12_r[w * h + 1] > 128);
    }
}
