use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Supported video codecs for ScrDeck streaming
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoCodec {
    H264,
    H265,
    AV1,
}

/// Type of video frame
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FrameType {
    /// Instantaneous Decoder Refresh (IDR) / Keyframe
    KeyFrame,
    /// Predictive frame (delta from previous frames)
    DeltaFrame,
}

/// Chunk packet for video frames sent over unreliable datagrams.
/// Supports splitting large video frames across multiple UDP datagrams.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoChunkPacket {
    /// Unique monotonically increasing frame identifier
    pub frame_id: u64,
    /// Capture timestamp in microseconds (for latency & jitter tracking)
    pub timestamp_us: u64,
    /// Video codec used
    pub codec: VideoCodec,
    /// Frame type (KeyFrame vs DeltaFrame)
    pub frame_type: FrameType,
    /// Index of this chunk (0..total_chunks - 1)
    pub chunk_index: u16,
    /// Total number of chunks comprising this frame
    pub total_chunks: u16,
    /// Display width in pixels
    pub width: u32,
    /// Display height in pixels
    pub height: u32,
    /// Raw video bitstream payload slice for this chunk
    pub data: Vec<u8>,
}

impl VideoChunkPacket {
    /// Splits an encoded video frame buffer into multiple datagram-sized chunks.
    pub fn split_frame(
        frame_id: u64,
        timestamp_us: u64,
        codec: VideoCodec,
        frame_type: FrameType,
        width: u32,
        height: u32,
        frame_bytes: &[u8],
        max_chunk_payload_size: usize,
    ) -> Vec<Self> {
        let max_chunk = if max_chunk_payload_size == 0 {
            1100
        } else {
            max_chunk_payload_size
        };

        if frame_bytes.is_empty() {
            return vec![Self {
                frame_id,
                timestamp_us,
                codec,
                frame_type,
                chunk_index: 0,
                total_chunks: 1,
                width,
                height,
                data: Vec::new(),
            }];
        }

        let chunks: Vec<&[u8]> = frame_bytes.chunks(max_chunk).collect();
        let total_chunks = chunks.len() as u16;

        chunks
            .into_iter()
            .enumerate()
            .map(|(i, slice)| Self {
                frame_id,
                timestamp_us,
                codec,
                frame_type,
                chunk_index: i as u16,
                total_chunks,
                width,
                height,
                data: slice.to_vec(),
            })
            .collect()
    }
}

/// Complete reassembled video frame
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssembledVideoFrame {
    pub frame_id: u64,
    pub timestamp_us: u64,
    pub codec: VideoCodec,
    pub frame_type: FrameType,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Helper to reassemble VideoChunkPackets arriving via datagrams
#[derive(Debug, Default)]
pub struct VideoFrameAssembler {
    last_completed_frame_id: u64,
    pending_frames: HashMap<u64, FrameCollector>,
}

#[derive(Debug)]
struct FrameCollector {
    timestamp_us: u64,
    codec: VideoCodec,
    frame_type: FrameType,
    total_chunks: u16,
    width: u32,
    height: u32,
    received_chunks: HashMap<u16, Vec<u8>>,
}

impl VideoFrameAssembler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds a chunk into the assembler. If this chunk completes a frame, returns `Some(AssembledVideoFrame)`.
    pub fn push_chunk(&mut self, chunk: VideoChunkPacket) -> Option<AssembledVideoFrame> {
        // Drop chunks belonging to already completed or older frames to avoid out-of-order stale frames
        if chunk.frame_id <= self.last_completed_frame_id {
            return None;
        }

        // Clean up stale pending frames that are older than this chunk by > 10 frames
        self.pending_frames.retain(|&id, _| id + 10 >= chunk.frame_id);

        let collector = self.pending_frames.entry(chunk.frame_id).or_insert_with(|| {
            FrameCollector {
                timestamp_us: chunk.timestamp_us,
                codec: chunk.codec,
                frame_type: chunk.frame_type,
                total_chunks: chunk.total_chunks,
                width: chunk.width,
                height: chunk.height,
                received_chunks: HashMap::with_capacity(chunk.total_chunks as usize),
            }
        });

        collector.received_chunks.insert(chunk.chunk_index, chunk.data);

        if collector.received_chunks.len() == collector.total_chunks as usize {
            if let Some(completed) = self.pending_frames.remove(&chunk.frame_id) {
                self.last_completed_frame_id = chunk.frame_id;

                let mut total_size = 0;
                for i in 0..completed.total_chunks {
                    if let Some(c) = completed.received_chunks.get(&i) {
                        total_size += c.len();
                    }
                }

                let mut full_data = Vec::with_capacity(total_size);
                for i in 0..completed.total_chunks {
                    if let Some(c) = completed.received_chunks.get(&i) {
                        full_data.extend_from_slice(c);
                    }
                }

                return Some(AssembledVideoFrame {
                    frame_id: chunk.frame_id,
                    timestamp_us: completed.timestamp_us,
                    codec: completed.codec,
                    frame_type: completed.frame_type,
                    width: completed.width,
                    height: completed.height,
                    data: full_data,
                });
            }
        }

        None
    }
}
