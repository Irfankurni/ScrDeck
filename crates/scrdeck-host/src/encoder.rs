use crate::capture::{bgra_to_nv12, bgra_to_yuv420};
use openh264::encoder::{
    BitRate, Encoder, EncoderConfig, FrameRate, FrameType as OpenH264FrameType, RateControlMode,
    UsageType,
};
use openh264::formats::YUVSlices;
use openh264::Timestamp;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub struct EncodedFrame<'a> {
    pub data: &'a [u8],
    pub is_keyframe: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HwBackendKind {
    VaapiCbr,
    VaapiCqp,
    Nvenc,
    Qsv,
    Amf,
    VideoToolbox,
}

impl HwBackendKind {
    fn label(self) -> &'static str {
        match self {
            Self::VaapiCbr | Self::VaapiCqp => "ffmpeg(h264_vaapi)",
            Self::Nvenc => "ffmpeg(h264_nvenc)",
            Self::Qsv => "ffmpeg(h264_qsv)",
            Self::Amf => "ffmpeg(h264_amf)",
            Self::VideoToolbox => "ffmpeg(h264_videotoolbox)",
        }
    }

    fn encoder_name(self) -> &'static str {
        match self {
            Self::VaapiCbr | Self::VaapiCqp => "h264_vaapi",
            Self::Nvenc => "h264_nvenc",
            Self::Qsv => "h264_qsv",
            Self::Amf => "h264_amf",
            Self::VideoToolbox => "h264_videotoolbox",
        }
    }
}

pub enum ActiveEncoder {
    Ffmpeg(Box<FfmpegPipeEncoder>),
    OpenH264(Box<OpenH264Encoder>),
}

impl ActiveEncoder {
    pub fn new(
        src_w: usize,
        src_h: usize,
        dst_w: usize,
        dst_h: usize,
        target_fps: u32,
        bitrate_kbps: u32,
    ) -> Result<Self, String> {
        match FfmpegPipeEncoder::try_new(src_w, src_h, dst_w, dst_h, target_fps, bitrate_kbps) {
            Ok(ff) => {
                tracing::info!("Using GPU hardware video encoder: {}", ff.name());
                Ok(Self::Ffmpeg(Box::new(ff)))
            }
            Err(reason) => {
                tracing::info!("Hardware encoder unavailable ({reason}); using OpenH264 fallback");
                let sw = OpenH264Encoder::new(src_w, src_h, dst_w, dst_h, target_fps, bitrate_kbps)?;
                Ok(Self::OpenH264(Box::new(sw)))
            }
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Ffmpeg(f) => f.name(),
            Self::OpenH264(_) => "openh264(cpu)",
        }
    }

    pub fn prefers_nv12(&self) -> bool {
        matches!(self, Self::Ffmpeg(_))
    }

    pub fn encode_bgra(
        &mut self,
        bgra: &[u8],
        stride: usize,
        src_w: usize,
        src_h: usize,
        force_keyframe: bool,
        timestamp_ms: u64,
    ) -> Result<EncodedFrame<'_>, String> {
        let fallback_params = match self {
            Self::Ffmpeg(f) => {
                let dst_w = f.dst_w;
                let dst_h = f.dst_h;
                let fps = f.fps;
                let bitrate_kbps = f.bitrate_kbps;
                match f.encode_bgra(bgra, stride, src_w, src_h) {
                    Ok(Some((buf_ptr, len, is_keyframe))) => {
                        // Safety: `buf_ptr` points into `f.last_frame_buf` which is valid until next call.
                        let slice = unsafe { std::slice::from_raw_parts(buf_ptr, len) };
                        return Ok(EncodedFrame {
                            data: slice,
                            is_keyframe,
                        });
                    }
                    Ok(None) => {
                        return Ok(EncodedFrame {
                            data: &[],
                            is_keyframe: false,
                        });
                    }
                    Err(e) => {
                        tracing::warn!("FFmpeg hardware encoder failed ({e}); falling back to OpenH264");
                        Some((dst_w, dst_h, fps, bitrate_kbps))
                    }
                }
            }
            Self::OpenH264(_) => None,
        };

        if let Some((dst_w, dst_h, fps, bitrate_kbps)) = fallback_params {
            let sw = OpenH264Encoder::new(src_w, src_h, dst_w, dst_h, fps, bitrate_kbps)?;
            *self = Self::OpenH264(Box::new(sw));
        }

        match self {
            Self::OpenH264(sw) => {
                sw.encode_bgra(bgra, stride, src_w, src_h, force_keyframe, timestamp_ms)
            }
            Self::Ffmpeg(_) => unreachable!(),
        }
    }

    /// Encodes a pre-converted NV12 frame (`dst_w * dst_h * 3 / 2`) via hardware pipe.
    pub fn encode_nv12(&mut self, nv12: &[u8]) -> Result<EncodedFrame<'_>, String> {
        match self {
            Self::Ffmpeg(f) => match f.encode_nv12(nv12)? {
                Some((buf_ptr, len, is_keyframe)) => {
                    let slice = unsafe { std::slice::from_raw_parts(buf_ptr, len) };
                    Ok(EncodedFrame {
                        data: slice,
                        is_keyframe,
                    })
                }
                None => Ok(EncodedFrame {
                    data: &[],
                    is_keyframe: false,
                }),
            },
            Self::OpenH264(_) => Err("OpenH264 backend expects BGRA input".to_string()),
        }
    }

    /// Re-encodes the previous frame without re-running pixel conversion (`WouldBlock` repeat).
    pub fn encode_repeat(
        &mut self,
        force_keyframe: bool,
        timestamp_ms: u64,
    ) -> Result<EncodedFrame<'_>, String> {
        match self {
            Self::Ffmpeg(f) => match f.encode_repeat()? {
                Some((buf_ptr, len, is_keyframe)) => {
                    let slice = unsafe { std::slice::from_raw_parts(buf_ptr, len) };
                    Ok(EncodedFrame {
                        data: slice,
                        is_keyframe,
                    })
                }
                None => Ok(EncodedFrame {
                    data: &[],
                    is_keyframe: false,
                }),
            },
            Self::OpenH264(sw) => sw.encode_cached_yuv(force_keyframe, timestamp_ms),
        }
    }

    pub fn reconfigure(&mut self, target_fps: u32, bitrate_kbps: u32) -> Result<(), String> {
        match self {
            Self::Ffmpeg(f) => f.reconfigure(target_fps, bitrate_kbps),
            Self::OpenH264(sw) => sw.reconfigure(target_fps, bitrate_kbps),
        }
    }
}

/// GPU hardware-accelerated H.264 encoder backed by `ffmpeg` stdin/stdout pipes.
pub struct FfmpegPipeEncoder {
    kind: HwBackendKind,
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    dst_h: usize,
    fps: u32,
    bitrate_kbps: u32,
    child: Child,
    in_tx: Option<SyncSender<Arc<Vec<u8>>>>,
    writer_thread: Option<JoinHandle<()>>,
    rx: Receiver<(Vec<u8>, bool)>,
    reader_thread: Option<JoinHandle<()>>,
    nv12_pool: [Arc<Vec<u8>>; 3],
    last_nv12: Option<Arc<Vec<u8>>>,
    x_offsets: Vec<usize>,
    last_frame_buf: Vec<u8>,
}

impl FfmpegPipeEncoder {
    fn try_new(
        src_w: usize,
        src_h: usize,
        dst_w: usize,
        dst_h: usize,
        target_fps: u32,
        bitrate_kbps: u32,
    ) -> Result<Self, String> {
        let kind = probe_working_hw_backend()?;
        Self::spawn_with_kind(kind, src_w, src_h, dst_w, dst_h, target_fps, bitrate_kbps)
    }

    fn spawn_with_kind(
        kind: HwBackendKind,
        src_w: usize,
        src_h: usize,
        dst_w: usize,
        dst_h: usize,
        target_fps: u32,
        bitrate_kbps: u32,
    ) -> Result<Self, String> {
        let fps = target_fps.clamp(1, 120);
        let kbps = bitrate_kbps.clamp(500, 50_000);
        let args = build_ffmpeg_args(kind, dst_w, dst_h, fps, kbps);

        let mut child = Command::new("ffmpeg")
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed spawning ffmpeg: {e}"))?;

        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Missing ffmpeg stdin".to_string())?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Missing ffmpeg stdout".to_string())?;

        // Dedicated async pipe writer overlaps stdin I/O with next-frame capture
        let (in_tx, in_rx) = mpsc::sync_channel::<Arc<Vec<u8>>>(1);
        let writer_thread = thread::Builder::new()
            .name("ScrDeck-FfmpegIn".to_string())
            .spawn(move || {
                while let Ok(nv12_arc) = in_rx.recv() {
                    if stdin.write_all(&nv12_arc).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| format!("Failed spawning ffmpeg writer thread: {e}"))?;

        let (tx, rx) = mpsc::sync_channel::<(Vec<u8>, bool)>(8);
        let reader_thread = thread::Builder::new()
            .name("ScrDeck-FfmpegOut".to_string())
            .spawn(move || {
                let mut splitter = AnnexBFrameSplitter::new();
                let mut chunk = vec![0u8; 256 * 1024];
                loop {
                    match stdout.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            splitter.push(&chunk[..n]);
                            while let Some(frame) = splitter.pop_frame() {
                                if tx.send(frame).is_err() {
                                    return;
                                }
                            }
                            // Flush single-write frames immediately without waiting 2 ms;
                            // only wait 1 ms if a huge read (>60 KB) may span two pipe writes.
                            if splitter.has_vcl() {
                                let wait_ms = if n >= 60_000 { 1 } else { 0 };
                                if !pipe_has_data(&stdout, wait_ms) {
                                    if let Some(frame) = splitter.flush_remaining() {
                                        if tx.send(frame).is_err() {
                                            return;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(last) = splitter.flush_remaining() {
                    let _ = tx.send(last);
                }
            })
            .map_err(|e| format!("Failed spawning ffmpeg reader thread: {e}"))?;

        let nv12_len = dst_w * dst_h * 3 / 2;
        let x_offsets = crate::capture::compute_x_offsets(src_w, dst_w);

        Ok(Self {
            kind,
            src_w,
            src_h,
            dst_w,
            dst_h,
            fps,
            bitrate_kbps: kbps,
            child,
            in_tx: Some(in_tx),
            writer_thread: Some(writer_thread),
            rx,
            reader_thread: Some(reader_thread),
            nv12_pool: [
                Arc::new(vec![0u8; nv12_len]),
                Arc::new(vec![0u8; nv12_len]),
                Arc::new(vec![0u8; nv12_len]),
            ],
            last_nv12: None,
            x_offsets,
            last_frame_buf: Vec::with_capacity(128 * 1024),
        })
    }

    fn name(&self) -> &'static str {
        self.kind.label()
    }

    fn reconfigure(&mut self, target_fps: u32, bitrate_kbps: u32) -> Result<(), String> {
        let fps = target_fps.clamp(1, 120);
        let kbps = bitrate_kbps.clamp(500, 50_000);
        if fps == self.fps && kbps == self.bitrate_kbps {
            return Ok(());
        }
        let replacement = Self::spawn_with_kind(
            self.kind,
            self.src_w,
            self.src_h,
            self.dst_w,
            self.dst_h,
            fps,
            kbps,
        )?;
        *self = replacement;
        Ok(())
    }

    fn acquire_nv12_slot(&mut self, expected_len: usize) -> &mut Arc<Vec<u8>> {
        if let Some(idx) = self
            .nv12_pool
            .iter_mut()
            .position(|a| Arc::get_mut(a).is_some())
        {
            let vec = Arc::get_mut(&mut self.nv12_pool[idx]).unwrap();
            if vec.len() != expected_len {
                vec.resize(expected_len, 0);
            }
            &mut self.nv12_pool[idx]
        } else {
            self.nv12_pool[0] = Arc::new(vec![0u8; expected_len]);
            &mut self.nv12_pool[0]
        }
    }

    fn recv_latest_output(&mut self, timeout: Duration) -> Result<Option<(*const u8, usize, bool)>, String> {
        let mut latest = match self.rx.recv_timeout(timeout) {
            Ok(item) => item,
            Err(RecvTimeoutError::Timeout) => return Ok(None),
            Err(RecvTimeoutError::Disconnected) => {
                return Err("FFmpeg encoder stdout closed unexpectedly".to_string());
            }
        };
        while let Ok(newer) = self.rx.try_recv() {
            latest = newer;
        }
        self.last_frame_buf = latest.0;
        Ok(Some((
            self.last_frame_buf.as_ptr(),
            self.last_frame_buf.len(),
            latest.1,
        )))
    }

    /// Submits a pre-converted NV12 frame (`dst_w * dst_h * 3 / 2`) into the async FFmpeg pipeline.
    fn encode_nv12(&mut self, nv12: &[u8]) -> Result<Option<(*const u8, usize, bool)>, String> {
        let expected_len = self.dst_w * self.dst_h * 3 / 2;
        if nv12.len() != expected_len {
            return Ok(None);
        }

        let arc_clone = {
            let slot = self.acquire_nv12_slot(expected_len);
            Arc::get_mut(slot).unwrap().copy_from_slice(nv12);
            Arc::clone(slot)
        };
        self.last_nv12 = Some(Arc::clone(&arc_clone));

        let in_tx = self
            .in_tx
            .as_ref()
            .ok_or_else(|| "FFmpeg stdin closed".to_string())?;
        in_tx
            .send(arc_clone)
            .map_err(|_| "FFmpeg writer channel closed".to_string())?;

        self.recv_latest_output(Duration::from_millis(20))
    }

    /// Re-encodes the cached NV12 frame with zero pixel conversion (`WouldBlock` tick repeat).
    fn encode_repeat(&mut self) -> Result<Option<(*const u8, usize, bool)>, String> {
        let Some(ref last) = self.last_nv12 else {
            return Ok(None);
        };
        let in_tx = self
            .in_tx
            .as_ref()
            .ok_or_else(|| "FFmpeg stdin closed".to_string())?;

        match in_tx.try_send(Arc::clone(last)) {
            Ok(()) | Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Disconnected(_)) => {
                return Err("FFmpeg writer channel closed".to_string());
            }
        }

        self.recv_latest_output(Duration::from_millis(16))
    }

    /// Converts BGRA -> NV12 (3.1 MB at 1080p) and streams it to ffmpeg GPU hardware encoder.
    fn encode_bgra(
        &mut self,
        bgra: &[u8],
        stride: usize,
        src_w: usize,
        src_h: usize,
    ) -> Result<Option<(*const u8, usize, bool)>, String> {
        if src_w != self.src_w || src_h != self.src_h {
            self.src_w = src_w;
            self.src_h = src_h;
            self.x_offsets = crate::capture::compute_x_offsets(src_w, self.dst_w);
        }

        let expected_row = src_w * 4;
        if stride < expected_row || bgra.len() < stride * (src_h.saturating_sub(1)) + expected_row {
            return Ok(None);
        }

        let expected_len = self.dst_w * self.dst_h * 3 / 2;
        let dst_w = self.dst_w;
        let dst_h = self.dst_h;
        let x_offsets = std::mem::take(&mut self.x_offsets);
        let arc_clone = {
            let slot = self.acquire_nv12_slot(expected_len);
            let buf = Arc::get_mut(slot).unwrap();
            bgra_to_nv12(bgra, stride, src_w, src_h, buf, dst_w, dst_h, &x_offsets);
            Arc::clone(slot)
        };
        self.x_offsets = x_offsets;
        self.last_nv12 = Some(Arc::clone(&arc_clone));

        let in_tx = self
            .in_tx
            .as_ref()
            .ok_or_else(|| "FFmpeg stdin closed".to_string())?;
        in_tx
            .send(arc_clone)
            .map_err(|_| "FFmpeg writer channel closed".to_string())?;

        self.recv_latest_output(Duration::from_millis(20))
    }
}

impl Drop for FfmpegPipeEncoder {
    fn drop(&mut self) {
        self.in_tx.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(handle) = self.writer_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.reader_thread.take() {
            let _ = handle.join();
        }
    }
}

fn map_bitrate_to_vaapi_qp(bitrate_kbps: u32) -> u32 {
    // 50 Mbps -> QP 18, 15 Mbps -> QP 24, 5 Mbps -> QP 30
    match bitrate_kbps {
        40_000.. => 18,
        25_000..=39_999 => 21,
        12_000..=24_999 => 24,
        7_000..=11_999 => 27,
        _ => 30,
    }
}

fn build_ffmpeg_args(
    kind: HwBackendKind,
    dst_w: usize,
    dst_h: usize,
    fps: u32,
    bitrate_kbps: u32,
) -> Vec<String> {
    let mut args = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-fflags".into(),
        "nobuffer".into(),
        "-flags".into(),
        "low_delay".into(),
        "-f".into(),
        "rawvideo".into(),
        "-pix_fmt".into(),
        "nv12".into(),
        "-s".into(),
        format!("{dst_w}x{dst_h}"),
        "-r".into(),
        fps.to_string(),
        "-i".into(),
        "pipe:0".into(),
    ];

    let gop = (fps * 2).to_string();
    let bitrate_bps = format!("{}k", bitrate_kbps);
    let bufsize_bps = format!("{}k", (bitrate_kbps / 2).max(500));

    match kind {
        HwBackendKind::VaapiCbr | HwBackendKind::VaapiCqp => {
            args.extend([
                "-vaapi_device".into(),
                "/dev/dri/renderD128".into(),
                "-vf".into(),
                "hwupload".into(),
                "-c:v".into(),
                "h264_vaapi".into(),
                "-profile:v".into(),
                "constrained_baseline".into(),
            ]);
            if kind == HwBackendKind::VaapiCbr {
                args.extend([
                    "-rc_mode".into(),
                    "CBR".into(),
                    "-b:v".into(),
                    bitrate_bps,
                    "-maxrate".into(),
                    format!("{}k", bitrate_kbps),
                    "-bufsize".into(),
                    bufsize_bps,
                ]);
            } else {
                args.extend([
                    "-rc_mode".into(),
                    "CQP".into(),
                    "-qp".into(),
                    map_bitrate_to_vaapi_qp(bitrate_kbps).to_string(),
                ]);
            }
            // Note: omit `-aud 1` because Intel iHD VA-API corrupts P-frame start codes when AUD is enabled.
            args.extend(["-g".into(), gop, "-bf".into(), "0".into()]);
        }
        HwBackendKind::Nvenc => {
            args.extend([
                "-c:v".into(),
                "h264_nvenc".into(),
                "-preset".into(),
                "p1".into(),
                "-tune".into(),
                "ull".into(),
                "-zerolatency".into(),
                "1".into(),
                "-rc".into(),
                "cbr".into(),
                "-b:v".into(),
                bitrate_bps,
                "-g".into(),
                gop,
                "-bf".into(),
                "0".into(),
            ]);
        }
        HwBackendKind::Qsv => {
            args.extend([
                "-c:v".into(),
                "h264_qsv".into(),
                "-preset".into(),
                "veryfast".into(),
                "-look_ahead".into(),
                "0".into(),
                "-b:v".into(),
                bitrate_bps,
                "-g".into(),
                gop,
                "-bf".into(),
                "0".into(),
            ]);
        }
        HwBackendKind::Amf => {
            args.extend([
                "-c:v".into(),
                "h264_amf".into(),
                "-usage".into(),
                "ultralowlatency".into(),
                "-rc".into(),
                "cbr".into(),
                "-b:v".into(),
                bitrate_bps,
                "-g".into(),
                gop,
                "-bf".into(),
                "0".into(),
            ]);
        }
        HwBackendKind::VideoToolbox => {
            args.extend([
                "-c:v".into(),
                "h264_videotoolbox".into(),
                "-realtime".into(),
                "1".into(),
                "-b:v".into(),
                bitrate_bps,
                "-g".into(),
                gop,
                "-bf".into(),
                "0".into(),
            ]);
        }
    }

    args.extend([
        "-flush_packets".into(),
        "1".into(),
        "-f".into(),
        "h264".into(),
        "pipe:1".into(),
    ]);
    args
}

fn probe_working_hw_backend() -> Result<HwBackendKind, String> {
    let enc_out = Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()
        .map_err(|e| format!("ffmpeg not found: {e}"))?;
    if !enc_out.status.success() {
        return Err("ffmpeg -encoders failed".to_string());
    }
    let available = String::from_utf8_lossy(&enc_out.stdout);

    let candidates: &[HwBackendKind] = if cfg!(target_os = "linux") {
        &[
            HwBackendKind::VaapiCbr,
            HwBackendKind::VaapiCqp,
            HwBackendKind::Nvenc,
            HwBackendKind::Qsv,
        ]
    } else if cfg!(target_os = "windows") {
        &[HwBackendKind::Nvenc, HwBackendKind::Qsv, HwBackendKind::Amf]
    } else if cfg!(target_os = "macos") {
        &[HwBackendKind::VideoToolbox]
    } else {
        &[]
    };

    for &kind in candidates {
        if !available.contains(kind.encoder_name()) {
            continue;
        }
        if matches!(kind, HwBackendKind::VaapiCbr | HwBackendKind::VaapiCqp)
            && !std::path::Path::new("/dev/dri/renderD128").exists()
        {
            continue;
        }
        if test_backend_single_frame(kind) {
            return Ok(kind);
        }
    }

    Err("no working GPU H.264 encoder detected in ffmpeg".to_string())
}

fn test_backend_single_frame(kind: HwBackendKind) -> bool {
    let mut args = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-f".into(),
        "lavfi".into(),
        "-i".into(),
        "color=c=black:s=128x128:r=30,format=nv12".into(),
        "-frames:v".into(),
        "1".into(),
    ];

    let full = build_ffmpeg_args(kind, 128, 128, 30, 5000);
    // Reuse encoding flags starting after `-i pipe:0`
    if let Some(idx) = full.iter().position(|a| a == "pipe:0") {
        args.extend(full[idx + 1..].iter().cloned());
    }
    // Replace trailing `pipe:1` with `-`? `pipe:1` works cleanly for `output()`.
    Command::new("ffmpeg")
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .map(|o| o.status.success() && !o.stdout.is_empty())
        .unwrap_or(false)
}

/// Splits an incoming Annex-B H.264 byte stream into complete Access Units (frames).
pub struct AnnexBFrameSplitter {
    buf: Vec<u8>,
}

impl AnnexBFrameSplitter {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(128 * 1024),
        }
    }

    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    pub fn pop_frame(&mut self) -> Option<(Vec<u8>, bool)> {
        let mut starts = find_nal_starts(&self.buf);
        if starts.len() < 2 {
            return None;
        }

        // Skip leading junk if any
        if starts[0].0 > 0 {
            self.buf.drain(..starts[0].0);
            starts = find_nal_starts(&self.buf);
            if starts.len() < 2 {
                return None;
            }
        }

        let mut has_vcl = false;
        let mut split_at = None;

        for (idx, &(pos, sc_len)) in starts.iter().enumerate() {
            let nal_header_pos = pos + sc_len;
            if nal_header_pos >= self.buf.len() {
                break;
            }
            let nal_type = self.buf[nal_header_pos] & 0x1F;
            let is_vcl = nal_type == 1 || nal_type == 5;

            if idx > 0 && has_vcl {
                let starts_new_au = match nal_type {
                    9 | 7 | 8 | 6 => true,
                    1 | 5 => self
                        .buf
                        .get(nal_header_pos + 1)
                        .map(|b| (b & 0x80) != 0)
                        .unwrap_or(false),
                    _ => false,
                };
                if starts_new_au {
                    split_at = Some(pos);
                    break;
                }
            }

            if is_vcl {
                has_vcl = true;
            }
        }

        let end = split_at?;
        let frame: Vec<u8> = self.buf.drain(..end).collect();
        let is_keyframe = contains_idr_or_sps(&frame);
        Some((frame, is_keyframe))
    }

    pub fn flush_remaining(&mut self) -> Option<(Vec<u8>, bool)> {
        if self.buf.is_empty() {
            return None;
        }
        let frame = std::mem::take(&mut self.buf);
        let is_keyframe = contains_idr_or_sps(&frame);
        Some((frame, is_keyframe))
    }

    pub fn has_vcl(&self) -> bool {
        for (pos, sc_len) in find_nal_starts(&self.buf) {
            if let Some(&hdr) = self.buf.get(pos + sc_len) {
                let nal_type = hdr & 0x1F;
                if nal_type == 1 || nal_type == 5 {
                    return true;
                }
            }
        }
        false
    }
}

fn pipe_has_data(stdout: &std::process::ChildStdout, timeout_ms: i32) -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;
        let mut pfd = libc::pollfd {
            fd: stdout.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        unsafe { libc::poll(&mut pfd, 1, timeout_ms) > 0 }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (stdout, timeout_ms);
        false
    }
}

fn find_nal_starts(data: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < data.len() {
        if data[i] == 0x00 && data[i + 1] == 0x00 {
            if data[i + 2] == 0x01 {
                out.push((i, 3));
                i += 3;
                continue;
            } else if i + 4 < data.len() && data[i + 2] == 0x00 && data[i + 3] == 0x01 {
                out.push((i, 4));
                i += 4;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn contains_idr_or_sps(annex_b: &[u8]) -> bool {
    for (pos, sc_len) in find_nal_starts(annex_b) {
        if let Some(&hdr) = annex_b.get(pos + sc_len) {
            let nal_type = hdr & 0x1F;
            if nal_type == 5 || nal_type == 7 {
                return true;
            }
        }
    }
    false
}

/// CPU software H.264 fallback powered by OpenH264 (`nasm`-accelerated when built with nasm).
pub struct OpenH264Encoder {
    encoder: Encoder,
    dst_w: usize,
    dst_h: usize,
    yuv_buf: Vec<u8>,
    annex_b_buf: Vec<u8>,
    x_offsets: Vec<usize>,
    cached_src_w: usize,
    fps: u32,
    bitrate_kbps: u32,
    needs_keyframe: bool,
}

impl OpenH264Encoder {
    pub fn new(
        src_w: usize,
        _src_h: usize,
        dst_w: usize,
        dst_h: usize,
        target_fps: u32,
        bitrate_kbps: u32,
    ) -> Result<Self, String> {
        let fps = target_fps.clamp(1, 120);
        let kbps = bitrate_kbps.clamp(500, 50_000);
        let encoder = Self::build_encoder(fps, kbps)?;

        let y_size = dst_w * dst_h;
        let uv_size = y_size / 4;
        let mut yuv_buf = vec![0u8; y_size + uv_size * 2];
        yuv_buf[..y_size].fill(16);
        yuv_buf[y_size..].fill(128);

        Ok(Self {
            encoder,
            dst_w,
            dst_h,
            yuv_buf,
            annex_b_buf: Vec::with_capacity(64 * 1024),
            x_offsets: Self::build_x_offsets(src_w, dst_w),
            cached_src_w: src_w,
            fps,
            bitrate_kbps: kbps,
            needs_keyframe: true,
        })
    }

    fn build_x_offsets(src_w: usize, dst_w: usize) -> Vec<usize> {
        if src_w != dst_w {
            (0..dst_w).map(|dx| ((dx * src_w) / dst_w) * 4).collect()
        } else {
            Vec::new()
        }
    }

    fn build_encoder(target_fps: u32, bitrate_kbps: u32) -> Result<Encoder, String> {
        let config = EncoderConfig::new()
            .usage_type(UsageType::ScreenContentRealTime)
            .max_frame_rate(FrameRate::from_hz(target_fps.clamp(1, 120) as f32))
            .bitrate(BitRate::from_bps(bitrate_kbps.clamp(500, 50_000) * 1000))
            .rate_control_mode(RateControlMode::Bitrate)
            .skip_frames(false)
            .num_threads(0);

        Encoder::with_api_config(openh264::OpenH264API::from_source(), config)
            .map_err(|e| format!("Failed to initialize OpenH264 encoder: {e}"))
    }

    pub fn reconfigure(&mut self, target_fps: u32, bitrate_kbps: u32) -> Result<(), String> {
        let fps = target_fps.clamp(1, 120);
        let kbps = bitrate_kbps.clamp(500, 50_000);
        if fps == self.fps && kbps == self.bitrate_kbps {
            return Ok(());
        }
        self.encoder = Self::build_encoder(fps, kbps)?;
        self.fps = fps;
        self.bitrate_kbps = kbps;
        self.needs_keyframe = true;
        Ok(())
    }

    pub fn encode_bgra(
        &mut self,
        bgra: &[u8],
        stride: usize,
        src_w: usize,
        src_h: usize,
        force_keyframe: bool,
        timestamp_ms: u64,
    ) -> Result<EncodedFrame<'_>, String> {
        if src_w != self.cached_src_w {
            self.cached_src_w = src_w;
            self.x_offsets = Self::build_x_offsets(src_w, self.dst_w);
        }

        if !bgra.is_empty() && src_h > 0 && bgra.len() >= src_h * 4 {
            bgra_to_yuv420(
                bgra,
                stride,
                src_w,
                src_h,
                &mut self.yuv_buf,
                self.dst_w,
                self.dst_h,
                &self.x_offsets,
            );
        }

        self.encode_cached_yuv(force_keyframe, timestamp_ms)
    }

    pub fn encode_cached_yuv(
        &mut self,
        force_keyframe: bool,
        timestamp_ms: u64,
    ) -> Result<EncodedFrame<'_>, String> {
        if force_keyframe || self.needs_keyframe {
            self.encoder.force_intra_frame();
            self.needs_keyframe = false;
        }

        let y_len = self.dst_w * self.dst_h;
        let uv_len = y_len / 4;
        let (y_plane, uv_planes) = self.yuv_buf.split_at(y_len);
        let (u_plane, v_plane) = uv_planes.split_at(uv_len);

        let yuv_slices = YUVSlices::new(
            (y_plane, u_plane, v_plane),
            (self.dst_w, self.dst_h),
            (self.dst_w, self.dst_w / 2, self.dst_w / 2),
        );

        let bitstream = self
            .encoder
            .encode_at(&yuv_slices, Timestamp::from_millis(timestamp_ms))
            .map_err(|e| format!("H264 encode error: {e}"))?;

        let ftype = bitstream.frame_type();
        if matches!(ftype, OpenH264FrameType::Skip | OpenH264FrameType::Invalid) {
            return Ok(EncodedFrame {
                data: &[],
                is_keyframe: false,
            });
        }

        let is_keyframe = matches!(ftype, OpenH264FrameType::IDR | OpenH264FrameType::I);
        self.annex_b_buf.clear();
        bitstream.write_vec(&mut self.annex_b_buf);

        Ok(EncodedFrame {
            data: &self.annex_b_buf,
            is_keyframe,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_annex_b_access_unit_splitter() {
        let mut splitter = AnnexBFrameSplitter::new();
        // Frame 1: AUD(9) + SPS(7) + PPS(8) + IDR(5)
        let f1 = [
            0x00, 0x00, 0x00, 0x01, 0x09, 0x10,
            0x00, 0x00, 0x00, 0x01, 0x67, 0x42, 0xC0,
            0x00, 0x00, 0x00, 0x01, 0x68, 0xCE, 0x3C,
            0x00, 0x00, 0x00, 0x01, 0x65, 0x88, 0x84,
        ];
        // Frame 2: AUD(9) + P-slice(1)
        let f2 = [
            0x00, 0x00, 0x00, 0x01, 0x09, 0x30,
            0x00, 0x00, 0x00, 0x01, 0x41, 0x9A, 0x22,
        ];
        // Partial Frame 3 start: AUD(9)
        let f3_head = [0x00, 0x00, 0x00, 0x01, 0x09, 0x30];

        // Feed in arbitrary chunks
        splitter.push(&f1[..12]);
        assert!(splitter.pop_frame().is_none());
        splitter.push(&f1[12..]);
        splitter.push(&f2[..8]);

        let (out1, kf1) = splitter.pop_frame().expect("Expected first frame");
        assert!(kf1);
        assert_eq!(out1, f1);

        splitter.push(&f2[8..]);
        splitter.push(&f3_head);

        let (out2, kf2) = splitter.pop_frame().expect("Expected second frame");
        assert!(!kf2);
        assert_eq!(out2, f2);

        let (out3, _) = splitter.flush_remaining().expect("Expected trailing bytes");
        assert_eq!(out3, f3_head);
    }

    fn make_moving_box_frame(w: usize, h: usize, step: usize) -> Vec<u8> {
        let mut bgra = vec![24u8; w * h * 4];
        let box_x = (step * 12) % (w.saturating_sub(32).max(1));
        for y in 40..72.min(h) {
            for x in box_x..(box_x + 32).min(w) {
                let idx = (y * w + x) * 4;
                bgra[idx] = 240;
                bgra[idx + 1] = 180;
                bgra[idx + 2] = 40;
                bgra[idx + 3] = 255;
            }
        }
        bgra
    }

    #[test]
    fn test_active_encoder_initializes() {
        let mut enc = ActiveEncoder::new(320, 240, 320, 240, 30, 5000)
            .expect("ActiveEncoder should initialize with VAAPI or OpenH264");
        eprintln!("ActiveEncoder initialized backend: {}", enc.name());
        let mut emitted = 0usize;
        let mut saw_keyframe = false;
        let mut saw_delta = false;
        for i in 0..12usize {
            let bgra = make_moving_box_frame(320, 240, i);
            let frame = enc
                .encode_bgra(&bgra, 320 * 4, 320, 240, i == 0, i as u64 * 33)
                .expect("Encode should succeed");
            if !frame.data.is_empty() {
                emitted += 1;
                if frame.is_keyframe {
                    saw_keyframe = true;
                } else {
                    saw_delta = true;
                }
            }
        }
        assert!(emitted >= 8, "Expected >= 8 emitted frames out of 12, got {emitted}");
        assert!(saw_keyframe, "Expected at least one keyframe");
        assert!(saw_delta, "Expected P-frame delta frames too");

        // Verify zero-CPU repeat frame works after encoding initial frames
        let prefers_nv12 = enc.prefers_nv12();
        let repeat = enc
            .encode_repeat(false, 400)
            .expect("encode_repeat should succeed");
        if prefers_nv12 {
            assert!(!repeat.data.is_empty(), "Expected repeated NV12 frame from ffmpeg");
        }
    }

    #[test]
    fn test_openh264_fallback_emits_keyframe_and_delta() {
        let mut sw = OpenH264Encoder::new(320, 240, 320, 240, 30, 5000)
            .expect("OpenH264Encoder should initialize");
        let mut emitted = 0usize;
        let mut saw_keyframe = false;
        let mut saw_delta = false;
        for i in 0..12usize {
            let bgra = make_moving_box_frame(320, 240, i);
            let frame = sw
                .encode_bgra(&bgra, 320 * 4, 320, 240, i == 0, i as u64 * 33)
                .expect("OpenH264 encode should succeed");
            if !frame.data.is_empty() {
                emitted += 1;
                if frame.is_keyframe {
                    saw_keyframe = true;
                } else {
                    saw_delta = true;
                }
            }
        }
        assert!(emitted >= 8, "Expected >= 8 emitted OpenH264 frames, got {emitted}");
        assert!(saw_keyframe, "Expected OpenH264 IDR keyframe");
        assert!(saw_delta, "Expected OpenH264 P-frame delta");
    }
}
