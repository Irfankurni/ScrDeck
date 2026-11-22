use openh264::encoder::{Encoder, EncoderConfig, RateControlMode};
use openh264::formats::YUVSlices;
use scrap::{Capturer, Display};
use std::io::ErrorKind;
use std::thread;
use std::time::Duration;

pub struct EncodedFrame {
    pub data: Vec<u8>,
    pub is_keyframe: bool,
}

pub struct ScreenStreamer {
    capturer: Capturer,
    encoder: Encoder,
    target_width: usize,
    target_height: usize,
    yuv_buf: Vec<u8>,
    src_width: usize,
    src_height: usize,
    has_initial_frame: bool,
}

impl ScreenStreamer {
    pub fn new(target_width: usize, target_height: usize) -> Result<Self, String> {
        let display =
            Display::primary().map_err(|e| format!("Failed to get primary display: {e}"))?;
        let src_width = display.width();
        let src_height = display.height();

        let capturer = Capturer::new(display)
            .map_err(|e| format!("Failed to initialize DXGI capturer: {e}"))?;

        let config = EncoderConfig::new()
            .max_frame_rate(60.0)
            .set_bitrate_bps(5_000_000)
            .rate_control_mode(RateControlMode::Bitrate)
            .enable_skip_frame(false);

        let encoder = Encoder::with_api_config(openh264::OpenH264API::from_source(), config)
            .map_err(|e| format!("Failed to initialize OpenH264 encoder: {e}"))?;

        let y_size = target_width * target_height;
        let uv_size = y_size / 4;
        let mut yuv_buf = vec![0u8; y_size + uv_size * 2];
        yuv_buf[..y_size].fill(16);
        yuv_buf[y_size..].fill(128);

        Ok(Self {
            capturer,
            encoder,
            target_width,
            target_height,
            yuv_buf,
            src_width,
            src_height,
            has_initial_frame: false,
        })
    }

    pub fn capture_and_encode(&mut self, force_keyframe: bool) -> Result<EncodedFrame, String> {
        let src_w = self.src_width;
        let src_h = self.src_height;
        let dst_w = self.target_width;
        let dst_h = self.target_height;

        match self.capturer.frame() {
            Ok(frame) => {
                let stride = frame.len() / src_h;
                Self::bgra_to_yuv420_fast(
                    &frame,
                    stride,
                    src_w,
                    src_h,
                    &mut self.yuv_buf,
                    dst_w,
                    dst_h,
                );
                self.has_initial_frame = true;
            }
            Err(ref e) if e.kind() == ErrorKind::WouldBlock => {
                if !self.has_initial_frame && !force_keyframe {
                    thread::sleep(Duration::from_millis(2));
                    return Ok(EncodedFrame {
                        data: Vec::new(),
                        is_keyframe: false,
                    });
                }
            }
            Err(e) => {
                thread::sleep(Duration::from_millis(5));
                return Err(format!("Screen capture error: {e}"));
            }
        }

        if force_keyframe {
            self.encoder.force_intra_frame();
        }

        let y_len = dst_w * dst_h;
        let uv_len = y_len / 4;
        let (y_plane, uv_planes) = self.yuv_buf.split_at(y_len);
        let (u_plane, v_plane) = uv_planes.split_at(uv_len);

        let yuv_slices = YUVSlices::new(
            (y_plane, u_plane, v_plane),
            (dst_w, dst_h),
            (dst_w, dst_w / 2, dst_w / 2),
        );

        let bitstream = self
            .encoder
            .encode(&yuv_slices)
            .map_err(|e| format!("H264 encode error: {e}"))?;

        let annex_b = bitstream.to_vec();
        let is_keyframe = contains_idr_nal(&annex_b);

        Ok(EncodedFrame {
            data: annex_b,
            is_keyframe,
        })
    }

    /// Processes 2x2 pixel blocks per iteration for ~4x faster BGRA -> YUV420p conversion
    fn bgra_to_yuv420_fast(
        bgra: &[u8],
        stride: usize,
        src_w: usize,
        src_h: usize,
        yuv_buf: &mut [u8],
        dst_w: usize,
        dst_h: usize,
    ) {
        let y_plane_size = dst_w * dst_h;
        let u_plane_offset = y_plane_size;
        let v_plane_offset = y_plane_size + (y_plane_size / 4);
        let half_dst_w = dst_w / 2;

        let x_offsets: Vec<usize> = (0..dst_w).map(|dx| ((dx * src_w) / dst_w) * 4).collect();

        let mut dy = 0;
        while dy + 1 < dst_h {
            let sy0 = (dy * src_h) / dst_h;
            let sy1 = ((dy + 1) * src_h) / dst_h;
            let row0 = sy0 * stride;
            let row1 = sy1 * stride;
            let y_row0 = dy * dst_w;
            let y_row1 = (dy + 1) * dst_w;
            let uv_row = (dy / 2) * half_dst_w;

            let mut dx = 0;
            while dx + 1 < dst_w {
                let x0 = x_offsets[dx];
                let x1 = x_offsets[dx + 1];

                let p00 = row0 + x0;
                let p01 = row0 + x1;
                let p10 = row1 + x0;
                let p11 = row1 + x1;

                if p11 + 2 >= bgra.len() {
                    dx += 2;
                    continue;
                }

                // Top-left pixel (also used for 4:2:0 chroma subsampling)
                let b00 = bgra[p00] as i32;
                let g00 = bgra[p00 + 1] as i32;
                let r00 = bgra[p00 + 2] as i32;
                yuv_buf[y_row0 + dx] = (((66 * r00 + 129 * g00 + 25 * b00 + 128) >> 8) + 16) as u8;

                // Top-right pixel
                let b01 = bgra[p01] as i32;
                let g01 = bgra[p01 + 1] as i32;
                let r01 = bgra[p01 + 2] as i32;
                yuv_buf[y_row0 + dx + 1] =
                    (((66 * r01 + 129 * g01 + 25 * b01 + 128) >> 8) + 16) as u8;

                // Bottom-left pixel
                let b10 = bgra[p10] as i32;
                let g10 = bgra[p10 + 1] as i32;
                let r10 = bgra[p10 + 2] as i32;
                yuv_buf[y_row1 + dx] = (((66 * r10 + 129 * g10 + 25 * b10 + 128) >> 8) + 16) as u8;

                // Bottom-right pixel
                let b11 = bgra[p11] as i32;
                let g11 = bgra[p11 + 1] as i32;
                let r11 = bgra[p11 + 2] as i32;
                yuv_buf[y_row1 + dx + 1] =
                    (((66 * r11 + 129 * g11 + 25 * b11 + 128) >> 8) + 16) as u8;

                // UV subsampled once per 2x2 block
                let uv_idx = uv_row + (dx / 2);
                yuv_buf[u_plane_offset + uv_idx] =
                    (((-38 * r00 - 74 * g00 + 112 * b00 + 128) >> 8) + 128) as u8;
                yuv_buf[v_plane_offset + uv_idx] =
                    (((112 * r00 - 94 * g00 - 18 * b00 + 128) >> 8) + 128) as u8;

                dx += 2;
            }
            dy += 2;
        }
    }
}

fn contains_idr_nal(annex_b: &[u8]) -> bool {
    let mut i = 0;
    while i + 4 < annex_b.len() {
        if annex_b[i] == 0x00 && annex_b[i + 1] == 0x00 {
            if annex_b[i + 2] == 0x01 {
                let nal_type = annex_b[i + 3] & 0x1F;
                if nal_type == 5 || nal_type == 7 {
                    return true;
                }
                i += 3;
                continue;
            } else if annex_b[i + 2] == 0x00 && annex_b[i + 3] == 0x01 {
                let nal_type = annex_b[i + 4] & 0x1F;
                if nal_type == 5 || nal_type == 7 {
                    return true;
                }
                i += 4;
                continue;
            }
        }
        i += 1;
    }
    false
}
