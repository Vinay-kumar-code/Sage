use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationKind {
    Line,
    Arrow,
    Rect,
    Square,
    Circle,
    Oval,
    Emoji,
    TextBox,
    Pointer,
    Spotlight,
    Step,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameMapping {
    pub monitor_id: String,
    pub screen_origin_x: i32, // may be negative (monitor left of primary)
    pub screen_origin_y: i32,
    pub screen_width_px: i32,
    pub screen_height_px: i32,
    pub dpi_scale: f32, // 1.0, 1.5, 2.0
    pub crop_x: f32,    // normalized [0..1]
    pub crop_y: f32,
    pub crop_w: f32,
    pub crop_h: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Annotation {
    pub id: String,
    pub kind: AnnotationKind,
    pub monitor_id: String,
    pub x: f32,        // screen DIP x
    pub y: f32,        // screen DIP y
    pub width: f32,    // DIP width (or dx for line/arrow)
    pub height: f32,   // DIP height (or dy for line/arrow)
    pub stroke_width: f32,
    pub corner_radius: f32,
    pub color: String,
    pub fill_color: Option<String>,
    pub opacity: f32,
    pub text: Option<String>,
    pub emoji: Option<String>,
    pub font_size: f32,
    pub pulse: bool,
    pub anchor_id: Option<String>,
    pub accessible_label: String,
    pub created_at: DateTime<Utc>,
    pub lifetime_secs: Option<u64>,
    #[serde(default)]
    pub end_x: Option<f32>,
    #[serde(default)]
    pub end_y: Option<f32>,
    #[serde(default)]
    pub step_number: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum AnnotationOp {
    Create { annotation: Annotation },
    Update { annotation: Annotation },
    Move { id: String, x: f32, y: f32 },
    Remove { id: String },
    Clear { monitor_id: Option<String> },
}

/// Maps normalized frame coordinates [0..1] into monitor DIP space, accounting for crop,
/// DPI scaling, and multi-monitor negative origins.
pub fn map_frame_point_to_dip(mapping: &FrameMapping, norm_x: f32, norm_y: f32) -> (f32, f32) {
    let scale = mapping.dpi_scale.max(0.5);
    let full_x = mapping.crop_x + norm_x.clamp(0.0, 1.0) * mapping.crop_w;
    let full_y = mapping.crop_y + norm_y.clamp(0.0, 1.0) * mapping.crop_h;
    let phys_x = mapping.screen_origin_x as f32 + full_x * mapping.screen_width_px as f32;
    let phys_y = mapping.screen_origin_y as f32 + full_y * mapping.screen_height_px as f32;
    (phys_x / scale, phys_y / scale)
}

#[derive(Debug, Default)]
pub struct OverlayStore {
    pub click_through: bool,
    pub edit_mode: bool,
    pub annotations: BTreeMap<String, Annotation>,
}

impl OverlayStore {
    pub fn new() -> Self {
        Self {
            click_through: true,
            edit_mode: false,
            annotations: BTreeMap::new(),
        }
    }

    pub fn apply(&mut self, op: AnnotationOp) {
        match op {
            AnnotationOp::Create { mut annotation }
            | AnnotationOp::Update { mut annotation } => {
                if annotation.kind == AnnotationKind::Square {
                    let side = annotation.width.max(annotation.height);
                    annotation.width = side;
                    annotation.height = side;
                }
                annotation.opacity = annotation.opacity.clamp(0.05, 1.0);
                self.annotations.insert(annotation.id.clone(), annotation);
            }
            AnnotationOp::Move { id, x, y } => {
                if let Some(item) = self.annotations.get_mut(&id) {
                    item.x = x;
                    item.y = y;
                }
            }
            AnnotationOp::Remove { id } => {
                self.annotations.remove(&id);
            }
            AnnotationOp::Clear { monitor_id } => {
                if let Some(mid) = monitor_id {
                    self.annotations.retain(|_, a| a.monitor_id != mid);
                } else {
                    self.annotations.clear();
                }
            }
        }
    }

    pub fn invalidate_anchor(&mut self, anchor_id: &str) {
        self.annotations
            .retain(|_, a| a.anchor_id.as_deref() != Some(anchor_id));
    }

    pub fn set_edit_mode(&mut self, edit: bool) {
        self.edit_mode = edit;
        self.click_through = !edit;
    }

    pub fn list(&self) -> Vec<Annotation> {
        self.annotations.values().cloned().collect()
    }

    pub fn expire_stale(&mut self) -> bool {
        let now = Utc::now();
        let before = self.annotations.len();
        self.annotations.retain(|_, a| {
            let Some(life) = a.lifetime_secs else {
                return true;
            };
            (now - a.created_at).num_milliseconds() < (life.saturating_mul(1000) as i64)
        });
        self.annotations.len() != before
    }
}

pub fn rest_caption(remaining: u64, strict_mode: bool) -> String {
    if strict_mode {
        format!("Look 20 feet away    ·    {remaining} s")
    } else {
        format!("Look 20 feet away    ·    {remaining} s    ·    Esc to skip")
    }
}

/// The main WebView owns capture. Secondary windows see only current display state.
#[derive(Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationStatus {
    pub phase: String,
    pub mode: String, // "" | "dictation" | "translate"
    pub preview: String,
    pub message: String,
}

/// Floating top-right system health or status notification (auto-closes after 10s).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemToast {
    pub id: String,
    pub severity: String, // "warning" | "info" | "error"
    pub category: String,
    pub title: String,
    pub message: String,
    pub metric_label: Option<String>,
    pub created_at_ms: i64,
    pub expires_at_ms: i64,
    pub duration_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_negative_origin_and_dpi_scaling() {
        let mapping = FrameMapping {
            monitor_id: "left-1".to_string(),
            screen_origin_x: -1920,
            screen_origin_y: 0,
            screen_width_px: 1920,
            screen_height_px: 1080,
            dpi_scale: 1.5,
            crop_x: 0.25,
            crop_y: 0.0,
            crop_w: 0.5,
            crop_h: 1.0,
        };
        let (x, y) = map_frame_point_to_dip(&mapping, 0.5, 0.5);
        assert!((x - (-960.0 / 1.5)).abs() < 0.01);
        assert!((y - (540.0 / 1.5)).abs() < 0.01);
    }

    #[test]
    fn square_enforces_equal_sides_and_anchor_removal() {
        let mut store = OverlayStore::new();
        store.apply(AnnotationOp::Create {
            annotation: Annotation {
                id: "sq1".into(),
                kind: AnnotationKind::Square,
                monitor_id: "primary".into(),
                x: 100.0,
                y: 120.0,
                width: 80.0,
                height: 40.0,
                stroke_width: 2.0,
                corner_radius: 6.0,
                color: "#58B994".into(),
                fill_color: None,
                opacity: 0.9,
                text: None,
                emoji: None,
                font_size: 14.0,
                pulse: false,
                anchor_id: Some("btn-bt".into()),
                accessible_label: "Select Bluetooth".into(),
                created_at: Utc::now(),
                lifetime_secs: None,
                end_x: None,
                end_y: None,
                step_number: None,
            },
        });
        assert_eq!(store.annotations["sq1"].width, 80.0);
        assert_eq!(store.annotations["sq1"].height, 80.0);
        store.invalidate_anchor("btn-bt");
        assert!(store.annotations.is_empty());
    }
}
