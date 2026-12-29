use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSource {
    pub id: String,
    pub kind: String, // "window" | "display" | "region"
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub dpi_scale: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionMask {
    pub x: f32, // normalized [0..1]
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CropRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameMetadata {
    pub frame_id: String,
    pub source_id: String,
    pub physical_bounds: [i32; 4],
    pub dpi_scale: f32,
    pub crop: CropRect,
    pub redactions_applied: usize,
    pub captured_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct QueuedFrame {
    pub meta: FrameMetadata,
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Applies local redaction masks directly onto an RGBA buffer BEFORE a frame can leave the device.
pub fn apply_rgba_redactions(rgba: &mut [u8], width: u32, height: u32, masks: &[RedactionMask]) {
    let w = width as usize;
    let h = height as usize;
    if rgba.len() < w * h * 4 {
        return;
    }
    for mask in masks {
        let x0 = (mask.x.clamp(0.0, 1.0) * w as f32).floor() as usize;
        let y0 = (mask.y.clamp(0.0, 1.0) * h as f32).floor() as usize;
        let x1 = ((mask.x + mask.width).clamp(0.0, 1.0) * w as f32).ceil() as usize;
        let y1 = ((mask.y + mask.height).clamp(0.0, 1.0) * h as f32).ceil() as usize;
        for y in y0..y1.min(h) {
            for x in x0..x1.min(w) {
                let idx = (y * w + x) * 4;
                rgba[idx] = 0;
                rgba[idx + 1] = 0;
                rgba[idx + 2] = 0;
                rgba[idx + 3] = 255;
            }
        }
    }
}

/// Bounded queue that keeps only the newest unsent frame to avoid stale guidance or memory bloat.
#[derive(Debug, Default)]
pub struct NewestFrameQueue {
    items: VecDeque<QueuedFrame>,
}

impl NewestFrameQueue {
    pub fn push_latest(&mut self, frame: QueuedFrame) {
        self.items.clear();
        self.items.push_back(frame);
    }

    pub fn pop_latest(&mut self) -> Option<QueuedFrame> {
        self.items.pop_back()
    }

    pub fn flush(&mut self) {
        self.items.clear();
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareSessionState {
    pub active: bool,
    pub mode: String, // "none" | "single_frame" | "live"
    pub source: Option<CaptureSource>,
    pub recipient_model: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub frames_sent: u64,
    pub stop_reason: Option<String>,
}

impl Default for ShareSessionState {
    fn default() -> Self {
        Self {
            active: false,
            mode: "none".to_string(),
            source: None,
            recipient_model: None,
            started_at: None,
            frames_sent: 0,
            stop_reason: None,
        }
    }
}

impl ShareSessionState {
    pub fn stop(&mut self, reason: &str, queue: &mut NewestFrameQueue) {
        self.active = false;
        self.mode = "none".to_string();
        self.source = None;
        self.recipient_model = None;
        self.started_at = None;
        self.frames_sent = 0;
        self.stop_reason = Some(reason.to_string());
        queue.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redaction_blacks_out_masked_region_locally() {
        let mut buf = vec![255u8; 4 * 4 * 4];
        apply_rgba_redactions(
            &mut buf,
            4,
            4,
            &[RedactionMask { x: 0.5, y: 0.5, width: 0.5, height: 0.5 }],
        );
        // Top-left remains white
        assert_eq!(&buf[0..4], &[255, 255, 255, 255]);
        // Bottom-right (3,3) is blacked out
        let idx = (3 * 4 + 3) * 4;
        assert_eq!(&buf[idx..idx + 4], &[0, 0, 0, 255]);
    }

    #[test]
    fn queue_keeps_only_newest_frame() {
        let mut q = NewestFrameQueue::default();
        let make = |id: &str| QueuedFrame {
            meta: FrameMetadata {
                frame_id: id.into(),
                source_id: "win1".into(),
                physical_bounds: [0, 0, 100, 100],
                dpi_scale: 1.0,
                crop: CropRect { x: 0.0, y: 0.0, width: 1.0, height: 1.0 },
                redactions_applied: 0,
                captured_at: Utc::now(),
            },
            rgba: vec![],
            width: 0,
            height: 0,
        };
        q.push_latest(make("f1"));
        q.push_latest(make("f2"));
        assert_eq!(q.len(), 1);
        assert_eq!(q.pop_latest().unwrap().meta.frame_id, "f2");
    }
}

/// Drop identical JPEGs before queueing them. A manual inspection always sends one frame.
#[derive(Default)]
pub struct FrameFilter(Option<u32>);
impl FrameFilter {
    pub fn accept(&mut self, frame: &[u8], force: bool) -> bool {
        let (mut a, mut b) = (1u32, 0u32);
        for chunk in frame.chunks(5552) {
            for &byte in chunk {
                a += u32::from(byte);
                b += a
            }
            a %= 65521;
            b %= 65521;
        }
        let sum = (b << 16) | a;
        self.0.replace(sum) != Some(sum) || force
    }
}
#[test]
fn dedup_allows_manual_inspection() {
    let mut filter = FrameFilter::default();
    assert!(filter.accept(b"Wikipedia", false));
    assert_eq!(filter.0, Some(0x11e60398));
    assert!(!filter.accept(b"Wikipedia", false));
    assert!(filter.accept(b"Wikipedia", true));
    assert!(filter.accept(b"changed", false));
}
