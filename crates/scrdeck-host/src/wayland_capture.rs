use memmap2::MmapMut;
use std::fs::File;
use std::io;
use std::os::fd::{AsFd, AsRawFd};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{
    wl_buffer::WlBuffer, wl_output::WlOutput, wl_registry, wl_shm, wl_shm_pool::WlShmPool,
};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::ext::image_capture_source::v1::client::{
    ext_image_capture_source_v1::ExtImageCaptureSourceV1,
    ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1, FailureReason},
    ext_image_copy_capture_manager_v1::{self, ExtImageCopyCaptureManagerV1},
    ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PixelOrder {
    Bgra,
    Rgba,
}

struct SharedFrame {
    data: Vec<u8>,
    width: usize,
    height: usize,
    is_nv12: bool,
    seq: u64,
    error: Option<String>,
}

struct ShmBuffer {
    _file: File,
    mmap: MmapMut,
    pool: WlShmPool,
    buffer: WlBuffer,
    width: u32,
    height: u32,
    pixel_order: PixelOrder,
}

impl ShmBuffer {
    fn new(
        shm: &wl_shm::WlShm,
        qh: &QueueHandle<CaptureState>,
        width: u32,
        height: u32,
        format: wl_shm::Format,
        pixel_order: PixelOrder,
    ) -> Result<Self, String> {
        let stride = width
            .checked_mul(4)
            .ok_or_else(|| "Wayland buffer width overflow".to_string())?;
        let byte_len = (stride as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| "Wayland buffer size overflow".to_string())?;

        // Prefer /dev/shm (tmpfs in RAM) to avoid disk writes for frame buffers
        let file = tempfile::tempfile_in("/dev/shm")
            .or_else(|_| tempfile::tempfile())
            .map_err(|e| format!("Failed creating Wayland SHM buffer file: {e}"))?;

        file.set_len(byte_len as u64)
            .map_err(|e| format!("Failed sizing Wayland SHM buffer: {e}"))?;

        let mmap = unsafe {
            MmapMut::map_mut(&file)
                .map_err(|e| format!("Failed mapping Wayland SHM buffer: {e}"))?
        };

        let pool = shm.create_pool(file.as_fd(), byte_len as i32, qh, ());
        let buffer = pool.create_buffer(
            0,
            width as i32,
            height as i32,
            stride as i32,
            format,
            qh,
            (),
        );

        Ok(Self {
            _file: file,
            mmap,
            pool,
            buffer,
            width,
            height,
            pixel_order,
        })
    }

    fn destroy(self) {
        self.buffer.destroy();
        self.pool.destroy();
    }
}

struct CaptureState {
    constraints_done: bool,
    pending_width: u32,
    pending_height: u32,
    shm_formats: Vec<wl_shm::Format>,
    session_stopped: bool,
    frame_ready: bool,
    frame_failed: Option<WEnum<FailureReason>>,
}

impl CaptureState {
    fn new() -> Self {
        Self {
            constraints_done: false,
            pending_width: 0,
            pending_height: 0,
            shm_formats: Vec::new(),
            session_stopped: false,
            frame_ready: false,
            frame_failed: None,
        }
    }

    fn choose_shm_format(&self) -> Option<(wl_shm::Format, PixelOrder)> {
        // Prefer Xrgb8888 / Argb8888 (little-endian BGRX / BGRA in memory) for zero-copy pass-through
        for &fmt in &self.shm_formats {
            if matches!(fmt, wl_shm::Format::Xrgb8888 | wl_shm::Format::Argb8888) {
                return Some((fmt, PixelOrder::Bgra));
            }
        }
        for &fmt in &self.shm_formats {
            if matches!(fmt, wl_shm::Format::Xbgr8888 | wl_shm::Format::Abgr8888) {
                return Some((fmt, PixelOrder::Rgba));
            }
        }
        None
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for CaptureState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm::WlShm, ()> for CaptureState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_shm::WlShm,
        _event: wl_shm::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlShmPool, ()> for CaptureState {
    fn event(
        _state: &mut Self,
        _proxy: &WlShmPool,
        _event: wayland_client::protocol::wl_shm_pool::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlBuffer, ()> for CaptureState {
    fn event(
        _state: &mut Self,
        _proxy: &WlBuffer,
        _event: wayland_client::protocol::wl_buffer::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlOutput, ()> for CaptureState {
    fn event(
        _state: &mut Self,
        _proxy: &WlOutput,
        _event: wayland_client::protocol::wl_output::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtOutputImageCaptureSourceManagerV1, ()> for CaptureState {
    fn event(
        _state: &mut Self,
        _proxy: &ExtOutputImageCaptureSourceManagerV1,
        _event: wayland_protocols::ext::image_capture_source::v1::client::ext_output_image_capture_source_manager_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtImageCaptureSourceV1, ()> for CaptureState {
    fn event(
        _state: &mut Self,
        _proxy: &ExtImageCaptureSourceV1,
        _event: wayland_protocols::ext::image_capture_source::v1::client::ext_image_capture_source_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtImageCopyCaptureManagerV1, ()> for CaptureState {
    fn event(
        _state: &mut Self,
        _proxy: &ExtImageCopyCaptureManagerV1,
        _event: ext_image_copy_capture_manager_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for CaptureState {
    fn event(
        state: &mut Self,
        _proxy: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            ext_image_copy_capture_session_v1::Event::BufferSize { width, height } => {
                state.pending_width = width;
                state.pending_height = height;
            }
            ext_image_copy_capture_session_v1::Event::ShmFormat { format } => {
                if let WEnum::Value(fmt) = format {
                    state.shm_formats.push(fmt);
                }
            }
            ext_image_copy_capture_session_v1::Event::Done => {
                state.constraints_done = true;
            }
            ext_image_copy_capture_session_v1::Event::Stopped => {
                state.session_stopped = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for CaptureState {
    fn event(
        state: &mut Self,
        _proxy: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            ext_image_copy_capture_frame_v1::Event::Ready => {
                state.frame_ready = true;
            }
            ext_image_copy_capture_frame_v1::Event::Failed { reason } => {
                state.frame_failed = Some(reason);
            }
            _ => {}
        }
    }
}

/// Pure-Rust Wayland screen capturer using `ext-image-copy-capture-v1` (COSMIC, wlroots, Sway, Hyprland).
pub struct WaylandCapturer {
    width: usize,
    height: usize,
    shared: Arc<Mutex<SharedFrame>>,
    nv12_target: Arc<(AtomicUsize, AtomicUsize)>,
    last_seq: u64,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl WaylandCapturer {
    pub fn new(prefer_secondary: bool) -> Result<Self, String> {
        let conn = Connection::connect_to_env()
            .map_err(|e| format!("Failed to connect to Wayland display: {e}"))?;

        let (globals, mut event_queue) = registry_queue_init::<CaptureState>(&conn)
            .map_err(|e| format!("Failed initializing Wayland registry: {e}"))?;
        let qh = event_queue.handle();

        let shm: wl_shm::WlShm = globals
            .bind(&qh, 1..=1, ())
            .map_err(|e| format!("Wayland compositor missing wl_shm: {e}"))?;

        let output_globals: Vec<_> = globals
            .contents()
            .clone_list()
            .into_iter()
            .filter(|g| g.interface == "wl_output")
            .collect();
        if output_globals.is_empty() {
            return Err("Wayland compositor has no wl_output".to_string());
        }
        let chosen_idx = if prefer_secondary && output_globals.len() > 1 {
            1
        } else {
            if prefer_secondary && output_globals.len() <= 1 {
                tracing::warn!(
                    "Extend mode requested, but only {} Wayland output detected; capturing primary output (create a second/vkms virtual display for true Extend)",
                    output_globals.len()
                );
            }
            0
        };
        let chosen_global = &output_globals[chosen_idx];
        let output: WlOutput = globals.registry().bind(
            chosen_global.name,
            chosen_global.version.min(4),
            &qh,
            (),
        );

        let source_mgr: ExtOutputImageCaptureSourceManagerV1 = globals
            .bind(&qh, 1..=1, ())
            .map_err(|e| format!("Wayland compositor does not advertise ext_output_image_capture_source_manager_v1: {e}"))?;
        let capture_mgr: ExtImageCopyCaptureManagerV1 = globals
            .bind(&qh, 1..=1, ())
            .map_err(|e| format!("Wayland compositor does not advertise ext_image_copy_capture_manager_v1: {e}"))?;

        let source = source_mgr.create_source(&output, &qh, ());
        let session = capture_mgr.create_session(
            &source,
            ext_image_copy_capture_manager_v1::Options::PaintCursors,
            &qh,
            (),
        );

        let mut state = CaptureState::new();
        for _ in 0..10 {
            event_queue
                .roundtrip(&mut state)
                .map_err(|e| format!("Wayland roundtrip failed: {e}"))?;
            if state.constraints_done || state.session_stopped {
                break;
            }
        }

        if state.session_stopped || !state.constraints_done {
            return Err("Wayland capture session stopped before advertising buffer constraints".to_string());
        }
        if state.pending_width < 2 || state.pending_height < 2 {
            return Err(format!(
                "Invalid Wayland capture dimensions: {}x{}",
                state.pending_width, state.pending_height
            ));
        }

        let (fmt, order) = state.choose_shm_format().ok_or_else(|| {
            format!(
                "No supported Wayland SHM format advertised (got {:?})",
                state.shm_formats
            )
        })?;

        let width = state.pending_width as usize;
        let height = state.pending_height as usize;
        let shm_buf_a = ShmBuffer::new(
            &shm,
            &qh,
            state.pending_width,
            state.pending_height,
            fmt,
            order,
        )?;
        let shm_buf_b = ShmBuffer::new(
            &shm,
            &qh,
            state.pending_width,
            state.pending_height,
            fmt,
            order,
        )?;

        let shared = Arc::new(Mutex::new(SharedFrame {
            data: vec![0u8; width * height * 4],
            width,
            height,
            is_nv12: false,
            seq: 0,
            error: None,
        }));
        let nv12_target = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
        let stop = Arc::new(AtomicBool::new(false));

        let worker_shared = Arc::clone(&shared);
        let worker_nv12 = Arc::clone(&nv12_target);
        let worker_stop = Arc::clone(&stop);

        let worker = thread::Builder::new()
            .name("ScrDeck-WaylandCapture".to_string())
            .spawn(move || {
                capture_loop(
                    conn,
                    event_queue,
                    state,
                    shm,
                    source_mgr,
                    capture_mgr,
                    source,
                    session,
                    [shm_buf_a, shm_buf_b],
                    worker_shared,
                    worker_nv12,
                    worker_stop,
                );
            })
            .map_err(|e| format!("Failed spawning Wayland capture thread: {e}"))?;

        tracing::info!("Wayland ext-image-copy-capture initialized ({width}x{height}, dual-SHM)");

        Ok(Self {
            width,
            height,
            shared,
            nv12_target,
            last_seq: 0,
            stop,
            worker: Some(worker),
        })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// Configures direct SHM-to-NV12 conversion in the Wayland capture thread (pass 0x0 to disable).
    pub fn set_nv12_target(&self, dst_w: usize, dst_h: usize) {
        self.nv12_target.0.store(dst_w, Ordering::Relaxed);
        self.nv12_target.1.store(dst_h, Ordering::Relaxed);
    }

    /// Swaps the newest captured frame (BGRA or pre-converted NV12) into `dst` with zero copy.
    pub fn read_frame_auto(&mut self, dst: &mut Vec<u8>) -> io::Result<(usize, usize, bool)> {
        let mut guard = self.shared.lock().unwrap();
        if let Some(ref err) = guard.error {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, err.clone()));
        }
        if guard.seq == self.last_seq {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        std::mem::swap(dst, &mut guard.data);
        self.last_seq = guard.seq;
        Ok((guard.width, guard.height, guard.is_nv12))
    }

    /// Swaps the newest captured BGRA frame into `dst` with zero copy, or returns `WouldBlock` if unchanged.
    pub fn read_frame(&mut self, dst: &mut Vec<u8>) -> io::Result<(usize, usize)> {
        let (w, h, _) = self.read_frame_auto(dst)?;
        Ok((w, h))
    }
}

impl Drop for WaylandCapturer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn arm_capture_frame(
    session: &ExtImageCopyCaptureSessionV1,
    qh: &QueueHandle<CaptureState>,
    shm_buf: &ShmBuffer,
    state: &mut CaptureState,
    conn: &Connection,
) -> ExtImageCopyCaptureFrameV1 {
    state.frame_ready = false;
    state.frame_failed = None;
    let frame = session.create_frame(qh, ());
    frame.attach_buffer(&shm_buf.buffer);
    frame.damage_buffer(0, 0, shm_buf.width as i32, shm_buf.height as i32);
    frame.capture();
    let _ = conn.flush();
    frame
}

#[allow(clippy::too_many_arguments)]
fn capture_loop(
    conn: Connection,
    mut event_queue: wayland_client::EventQueue<CaptureState>,
    mut state: CaptureState,
    shm: wl_shm::WlShm,
    _source_mgr: ExtOutputImageCaptureSourceManagerV1,
    _capture_mgr: ExtImageCopyCaptureManagerV1,
    source: ExtImageCaptureSourceV1,
    session: ExtImageCopyCaptureSessionV1,
    mut shm_buffers: [ShmBuffer; 2],
    shared: Arc<Mutex<SharedFrame>>,
    nv12_target: Arc<(AtomicUsize, AtomicUsize)>,
    stop: Arc<AtomicBool>,
) {
    let qh = event_queue.handle();
    let mut cur_idx = 0usize;
    let mut scratch = Vec::<u8>::with_capacity((shm_buffers[0].width * shm_buffers[0].height * 3) as usize / 2);
    let mut cached_x_src = 0usize;
    let mut cached_x_dst = 0usize;
    let mut x_offsets = Vec::<usize>::new();

    let mut inflight = Some(arm_capture_frame(
        &session,
        &qh,
        &shm_buffers[cur_idx],
        &mut state,
        &conn,
    ));

    while !stop.load(Ordering::Relaxed) && !state.session_stopped {
        // Reallocate dual ping-pong SHM buffers if compositor updated output dimensions
        let needs_resize = state.constraints_done
            && (state.pending_width != shm_buffers[0].width
                || state.pending_height != shm_buffers[0].height)
            && state.pending_width >= 2
            && state.pending_height >= 2;

        if needs_resize {
            if let Some(old_frame) = inflight.take() {
                old_frame.destroy();
            }
            if let Some((fmt, order)) = state.choose_shm_format() {
                if let (Ok(new_a), Ok(new_b)) = (
                    ShmBuffer::new(&shm, &qh, state.pending_width, state.pending_height, fmt, order),
                    ShmBuffer::new(&shm, &qh, state.pending_width, state.pending_height, fmt, order),
                ) {
                    let [old_a, old_b] = std::mem::replace(&mut shm_buffers, [new_a, new_b]);
                    old_a.destroy();
                    old_b.destroy();
                    cur_idx = 0;
                }
            }
        }

        if inflight.is_none() {
            inflight = Some(arm_capture_frame(
                &session,
                &qh,
                &shm_buffers[cur_idx],
                &mut state,
                &conn,
            ));
        }

        while !stop.load(Ordering::Relaxed)
            && !state.session_stopped
            && !state.frame_ready
            && state.frame_failed.is_none()
        {
            if let Err(e) = dispatch_with_timeout(&conn, &mut event_queue, &mut state, 100) {
                let mut guard = shared.lock().unwrap();
                guard.error = Some(format!("Wayland dispatch error: {e}"));
                if let Some(f) = inflight.take() {
                    f.destroy();
                }
                session.destroy();
                source.destroy();
                for buf in shm_buffers {
                    buf.destroy();
                }
                return;
            }
        }

        if let Some(done_frame) = inflight.take() {
            done_frame.destroy();
        }

        if state.frame_ready {
            let done_idx = cur_idx;
            cur_idx ^= 1;

            // Arm the next capture on the alternate SHM buffer BEFORE converting pixels
            // so compositor vblank capture overlaps with our SHM->NV12 conversion.
            if !stop.load(Ordering::Relaxed)
                && !state.session_stopped
                && state.pending_width == shm_buffers[cur_idx].width
                && state.pending_height == shm_buffers[cur_idx].height
            {
                inflight = Some(arm_capture_frame(
                    &session,
                    &qh,
                    &shm_buffers[cur_idx],
                    &mut state,
                    &conn,
                ));
            }

            let done_buf = &shm_buffers[done_idx];
            let src_w = done_buf.width as usize;
            let src_h = done_buf.height as usize;
            let dst_w = nv12_target.0.load(Ordering::Relaxed);
            let dst_h = nv12_target.1.load(Ordering::Relaxed);
            let use_nv12 = dst_w >= 2 && dst_h >= 2;

            if use_nv12 {
                if src_w != cached_x_src || dst_w != cached_x_dst {
                    x_offsets = crate::capture::compute_x_offsets(src_w, dst_w);
                    cached_x_src = src_w;
                    cached_x_dst = dst_w;
                }
                scratch.resize(dst_w * dst_h * 3 / 2, 0);
                match done_buf.pixel_order {
                    PixelOrder::Bgra => crate::capture::bgra_to_nv12(
                        &done_buf.mmap,
                        src_w * 4,
                        src_w,
                        src_h,
                        &mut scratch,
                        dst_w,
                        dst_h,
                        &x_offsets,
                    ),
                    PixelOrder::Rgba => crate::capture::rgba_to_nv12(
                        &done_buf.mmap,
                        src_w * 4,
                        src_w,
                        src_h,
                        &mut scratch,
                        dst_w,
                        dst_h,
                        &x_offsets,
                    ),
                }
            } else {
                scratch.resize(done_buf.mmap.len(), 0);
                copy_shm_to_bgra(&done_buf.mmap, &mut scratch, done_buf.pixel_order);
            }

            // Hold mutex only for ~50ns pointer swap
            let mut guard = shared.lock().unwrap();
            std::mem::swap(&mut guard.data, &mut scratch);
            guard.width = src_w;
            guard.height = src_h;
            guard.is_nv12 = use_nv12;
            guard.seq += 1;
        }

        if let Some(reason) = state.frame_failed {
            match reason {
                WEnum::Value(FailureReason::BufferConstraints) => {
                    state.constraints_done = false;
                    let _ = event_queue.roundtrip(&mut state);
                }
                WEnum::Value(FailureReason::Stopped) => {
                    state.session_stopped = true;
                }
                _ => {
                    thread::sleep(std::time::Duration::from_millis(10));
                }
            }
        }
    }

    if let Some(f) = inflight.take() {
        f.destroy();
    }
    session.destroy();
    source.destroy();
    for buf in shm_buffers {
        buf.destroy();
    }
}

fn dispatch_with_timeout(
    conn: &Connection,
    event_queue: &mut wayland_client::EventQueue<CaptureState>,
    state: &mut CaptureState,
    timeout_ms: i32,
) -> Result<(), String> {
    event_queue
        .dispatch_pending(state)
        .map_err(|e| e.to_string())?;
    conn.flush().map_err(|e| e.to_string())?;

    if let Some(guard) = conn.prepare_read() {
        let fd = guard.connection_fd().as_raw_fd();
        let mut pfd = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let rc = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
        if rc > 0 {
            let _ = guard.read();
        } else {
            drop(guard);
        }
    }

    event_queue
        .dispatch_pending(state)
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn copy_shm_to_bgra(src: &[u8], dst: &mut [u8], order: PixelOrder) {
    match order {
        PixelOrder::Bgra => {
            dst.copy_from_slice(src);
        }
        PixelOrder::Rgba => {
            for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = s[3];
            }
        }
    }
}

/// Returns `true` when running inside a Wayland desktop session.
pub fn is_wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE")
            .map(|v| v.eq_ignore_ascii_case("wayland"))
            .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_copy_shm_to_bgra_swaps_rgba() {
        let src = [10u8, 20, 30, 255, 40, 50, 60, 255];
        let mut dst = vec![0u8; 8];
        copy_shm_to_bgra(&src, &mut dst, PixelOrder::Bgra);
        assert_eq!(dst, src);

        copy_shm_to_bgra(&src, &mut dst, PixelOrder::Rgba);
        assert_eq!(dst, [30u8, 20, 10, 255, 60, 50, 40, 255]);
    }

    #[test]
    fn test_live_wayland_capture_when_session_present() {
        if !is_wayland_session() {
            return;
        }
        let mut cap = WaylandCapturer::new(false)
            .expect("WaylandCapturer::new failed on live Wayland");
        assert!(cap.width() >= 2 && cap.height() >= 2);
        let mut buf = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut captured = None;
        while std::time::Instant::now() < deadline {
            match cap.read_frame(&mut buf) {
                Ok(dims) => {
                    captured = Some(dims);
                    break;
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(e) => panic!("Wayland read_frame failed: {e}"),
            }
        }
        let (w, h) = captured.expect("Timed out waiting for first Wayland frame");
        assert_eq!(buf.len(), w * h * 4);
        assert!(buf.iter().any(|&b| b != 0), "Captured Wayland frame was all zeros");
    }
}
