use chrono::{DateTime, Utc};
use regex::Regex;
use sage_core::ThemePalette;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetKind {
    Native,
    Panel,
    Html,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetWindow {
    pub monitor: String,
    pub bounds_dip: [i32; 4], // x, y, width, height
    pub always_on_top: bool,
    pub click_through: bool,
    pub opacity: f32,
    pub locked: bool,
    pub visible: bool,
}

impl Default for WidgetWindow {
    fn default() -> Self {
        Self {
            monitor: "primary".to_string(),
            bounds_dip: [40, 96, 340, 280],
            always_on_top: true,
            click_through: false,
            opacity: 0.96,
            locked: false,
            visible: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WidgetBlock {
    Clock { id: String },
    Timer { id: String, binding: String },
    AudioMeter { id: String },
    ResourceGraph { id: String },
    Checklist { id: String, items: Vec<ChecklistItem> },
    Text { id: String, label: Option<String>, editable: bool, value: String },
    Markdown { id: String, content: String },
    Table { id: String, headers: Vec<String>, rows: Vec<Vec<String>> },
    Html { id: String, html: String, css: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecklistItem {
    pub id: String,
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetRecord {
    pub id: String,
    pub revision: u32,
    pub kind: WidgetKind,
    pub title: String,
    pub window: WidgetWindow,
    pub theme: String, // "inherit" or explicit hex
    pub blocks: Vec<WidgetBlock>,
    pub grants: Vec<String>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedLayout {
    pub name: String,
    pub widgets: Vec<(String, WidgetWindow)>,
    pub saved_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorWorkArea {
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateOutcome {
    pub applied: bool,
    pub conflict: Option<String>,
    pub widget: WidgetRecord,
}

/// Validates and sanitizes custom HTML/CSS widget content so it cannot run scripts,
/// load external resources, navigate, or call host APIs.
pub fn sanitize_widget_html(html: &str, css: &str) -> Result<(String, String), String> {
    static DANGEROUS_TAGS: OnceLock<Regex> = OnceLock::new();
    static EVENT_ATTRS: OnceLock<Regex> = OnceLock::new();
    static DANGEROUS_URLS: OnceLock<Regex> = OnceLock::new();
    static DANGEROUS_CSS: OnceLock<Regex> = OnceLock::new();

    let tags_re = DANGEROUS_TAGS.get_or_init(|| {
        Regex::new(r"(?is)<\s*/?\s*(script|iframe|frame|frameset|object|embed|applet|link|meta|base|svg\s+onload)[^>]*>").unwrap()
    });
    let event_re = EVENT_ATTRS.get_or_init(|| {
        Regex::new(r#"(?is)\s+on[a-z0-9_-]+\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)"#).unwrap()
    });
    let url_re = DANGEROUS_URLS.get_or_init(|| {
        Regex::new(r#"(?is)(href|src|action|xlink:href)\s*=\s*["']?\s*(javascript:|vbscript:|data\s*:\s*text/html|https?://|//)"#).unwrap()
    });
    let css_re = DANGEROUS_CSS.get_or_init(|| {
        Regex::new(r#"(?is)(@import|expression\s*\(|javascript:|behavior\s*:|url\s*\(\s*["']?\s*(https?:|//))"#).unwrap()
    });

    if html.len() > 128_000 || css.len() > 64_000 {
        return Err("Widget markup exceeds size limit.".to_string());
    }
    if tags_re.is_match(html) {
        return Err("Invalid widget HTML: active tags like <script>, <iframe>, <object>, <meta>, or <link> are blocked.".to_string());
    }
    if event_re.is_match(html) {
        return Err("Invalid widget HTML: inline event handlers (on*=) are blocked.".to_string());
    }
    if url_re.is_match(html) {
        return Err("Invalid widget HTML: scripts and unapproved external URLs are blocked.".to_string());
    }
    if css_re.is_match(css) {
        return Err("Invalid widget CSS: @import, expression(), and external url() loads are blocked.".to_string());
    }

    Ok((html.to_string(), css.to_string()))
}

/// Builds a sandboxed srcdoc HTML document with CSP and unified --sage-* CSS variables.
pub fn build_isolated_srcdoc(html: &str, css: &str, palette: &ThemePalette) -> Result<String, String> {
    let (clean_html, clean_css) = sanitize_widget_html(html, css)?;
    let vars = palette
        .css_vars
        .iter()
        .map(|(k, v)| format!("{k}: {v};"))
        .collect::<Vec<_>>()
        .join(" ");

    Ok(format!(
        r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:;">
<style>
:root {{ {vars} }}
* {{ box-sizing: border-box; }}
body {{
  margin: 0;
  padding: 12px;
  font-family: "Segoe UI Variable", "Segoe UI", system-ui, sans-serif;
  background: transparent;
  color: #e6eeeb;
}}
{clean_css}
</style>
</head>
<body>{clean_html}</body>
</html>"#
    ))
}

/// Clamps widget geometry back into the available desktop work area after monitor changes.
pub fn clamp_bounds_to_work_areas(window: &WidgetWindow, areas: &[MonitorWorkArea]) -> WidgetWindow {
    let mut next = window.clone();
    if areas.is_empty() {
        return next;
    }
    let area = areas
        .iter()
        .find(|a| a.id == window.monitor)
        .unwrap_or(&areas[0]);

    let w = next.bounds_dip[2].clamp(180, area.width.max(180));
    let h = next.bounds_dip[3].clamp(100, area.height.max(100));
    let max_x = area.x + (area.width - w).max(0);
    let max_y = area.y + (area.height - h).max(0);
    next.bounds_dip[0] = next.bounds_dip[0].clamp(area.x, max_x);
    next.bounds_dip[1] = next.bounds_dip[1].clamp(area.y, max_y);
    next.bounds_dip[2] = w;
    next.bounds_dip[3] = h;
    next.opacity = next.opacity.clamp(0.25, 1.0);
    next
}

pub fn default_study_panel() -> WidgetRecord {
    WidgetRecord {
        id: "study-panel".to_string(),
        revision: 1,
        kind: WidgetKind::Panel,
        title: "Study session".to_string(),
        window: WidgetWindow::default(),
        theme: "inherit".to_string(),
        blocks: vec![
            WidgetBlock::Timer {
                id: "clock".to_string(),
                binding: "timer.focus.remaining".to_string(),
            },
            WidgetBlock::Timer {
                id: "eye".to_string(),
                binding: "timer.eyecare.remaining".to_string(),
            },
            WidgetBlock::Checklist {
                id: "tasks".to_string(),
                items: vec![
                    ChecklistItem {
                        id: "item-1".to_string(),
                        text: "Read notes".to_string(),
                        done: false,
                    },
                    ChecklistItem {
                        id: "item-2".to_string(),
                        text: "Review slides".to_string(),
                        done: false,
                    },
                ],
            },
            WidgetBlock::Text {
                id: "memo".to_string(),
                label: Some("Notes".to_string()),
                editable: true,
                value: "Questions for class".to_string(),
            },
        ],
        grants: vec![
            "timer.focus.read".to_string(),
            "timer.eyecare.read".to_string(),
        ],
        updated_at: Utc::now(),
    }
}

#[derive(Debug, Default)]
pub struct WidgetHistory {
    undo_stack: HashMap<String, Vec<WidgetRecord>>,
    redo_stack: HashMap<String, Vec<WidgetRecord>>,
}

impl WidgetHistory {
    pub fn record_before_edit(&mut self, prev: &WidgetRecord) {
        let stack = self.undo_stack.entry(prev.id.clone()).or_default();
        stack.push(prev.clone());
        if stack.len() > 50 {
            stack.remove(0);
        }
        self.redo_stack.remove(&prev.id);
    }

    pub fn undo(&mut self, current: &WidgetRecord) -> Option<WidgetRecord> {
        let prev = self.undo_stack.get_mut(&current.id)?.pop()?;
        self.redo_stack
            .entry(current.id.clone())
            .or_default()
            .push(current.clone());
        Some(prev)
    }

    pub fn redo(&mut self, current: &WidgetRecord) -> Option<WidgetRecord> {
        let next = self.redo_stack.get_mut(&current.id)?.pop()?;
        self.undo_stack
            .entry(current.id.clone())
            .or_default()
            .push(current.clone());
        Some(next)
    }
}

/// Updates a single checklist item without resetting timers or overwriting other fields.
pub fn update_checklist_item(
    current: &WidgetRecord,
    block_id: &str,
    item_index: usize,
    new_text: String,
    expected_revision: Option<u32>,
) -> UpdateOutcome {
    if let Some(exp) = expected_revision {
        if exp != current.revision {
            return UpdateOutcome {
                applied: false,
                conflict: Some(format!(
                    "Widget changed while editing (expected rev {exp}, current rev {}). Review both versions before applying.",
                    current.revision
                )),
                widget: current.clone(),
            };
        }
    }

    let mut next = current.clone();
    for block in &mut next.blocks {
        if let WidgetBlock::Checklist { id, items } = block {
            if id == block_id {
                if let Some(item) = items.get_mut(item_index) {
                    item.text = new_text;
                    next.revision += 1;
                    next.updated_at = Utc::now();
                    return UpdateOutcome {
                        applied: true,
                        conflict: None,
                        widget: next,
                    };
                }
            }
        }
    }

    UpdateOutcome {
        applied: false,
        conflict: Some("Checklist block or item index not found.".to_string()),
        widget: current.clone(),
    }
}

/// Toggles a checklist item's `done` flag without resetting timers or overwriting sibling items.
pub fn toggle_checklist_item(
    current: &WidgetRecord,
    block_id: &str,
    item_index: usize,
    expected_revision: Option<u32>,
) -> UpdateOutcome {
    if let Some(exp) = expected_revision {
        if exp != current.revision {
            return UpdateOutcome {
                applied: false,
                conflict: Some(format!(
                    "Widget changed while editing (expected rev {exp}, current rev {}).",
                    current.revision
                )),
                widget: current.clone(),
            };
        }
    }
    let mut next = current.clone();
    for block in &mut next.blocks {
        if let WidgetBlock::Checklist { id, items } = block {
            if id == block_id {
                if let Some(item) = items.get_mut(item_index) {
                    item.done = !item.done;
                    next.revision += 1;
                    next.updated_at = Utc::now();
                    return UpdateOutcome {
                        applied: true,
                        conflict: None,
                        widget: next,
                    };
                }
            }
        }
    }
    UpdateOutcome {
        applied: false,
        conflict: Some("Checklist block or item index not found.".to_string()),
        widget: current.clone(),
    }
}

/// Updates an editable text block inside a widget without touching timers or checklists.
pub fn update_text_block(
    current: &WidgetRecord,
    block_id: &str,
    new_value: String,
    expected_revision: Option<u32>,
) -> UpdateOutcome {
    if let Some(exp) = expected_revision {
        if exp != current.revision {
            return UpdateOutcome {
                applied: false,
                conflict: Some(format!(
                    "Widget changed while editing (expected rev {exp}, current rev {}).",
                    current.revision
                )),
                widget: current.clone(),
            };
        }
    }
    let mut next = current.clone();
    for block in &mut next.blocks {
        if let WidgetBlock::Text { id, editable, value, .. } = block {
            if id == block_id {
                if !*editable {
                    return UpdateOutcome {
                        applied: false,
                        conflict: Some("This text block is read-only.".to_string()),
                        widget: current.clone(),
                    };
                }
                *value = new_value;
                next.revision += 1;
                next.updated_at = Utc::now();
                return UpdateOutcome {
                    applied: true,
                    conflict: None,
                    widget: next,
                };
            }
        }
    }
    UpdateOutcome {
        applied: false,
        conflict: Some("Text block not found.".to_string()),
        widget: current.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sage_core::{derive_palette, ThemeMode};

    #[test]
    fn sanitizer_blocks_scripts_and_external_urls() {
        assert!(sanitize_widget_html("<script>alert(1)</script>", "").is_err());
        assert!(sanitize_widget_html("<div onclick=\"x()\">hi</div>", "").is_err());
        assert!(sanitize_widget_html("<img src=\"https://evil.example/x.png\">", "").is_err());
        assert!(sanitize_widget_html("<div>ok</div>", "@import url('https://evil.example/a.css');").is_err());
        let p = derive_palette("#58B994", ThemeMode::Dark, 1);
        let doc = build_isolated_srcdoc("<div class='card'>Focus</div>", ".card { color: var(--sage-accent); }", &p).unwrap();
        assert!(doc.contains("--sage-accent: #58B994;"));
        assert!(doc.contains("default-src 'none'"));
    }

    #[test]
    fn clamp_keeps_widget_on_screen_after_monitor_removal() {
        let w = WidgetWindow {
            monitor: "monitor-2".to_string(),
            bounds_dip: [2500, 1400, 340, 280],
            ..WidgetWindow::default()
        };
        let clamped = clamp_bounds_to_work_areas(
            &w,
            &[MonitorWorkArea {
                id: "primary".to_string(),
                x: 0,
                y: 0,
                width: 1920,
                height: 1040,
            }],
        );
        assert!(clamped.bounds_dip[0] <= 1920 - 340);
        assert!(clamped.bounds_dip[1] <= 1040 - 280);
    }

    #[test]
    fn update_single_task_preserves_revision_conflict_check() {
        let panel = default_study_panel();
        let ok = update_checklist_item(&panel, "tasks", 1, "Review slides v2".into(), Some(1));
        assert!(ok.applied);
        assert_eq!(ok.widget.revision, 2);
        let conflict = update_checklist_item(&ok.widget, "tasks", 1, "Stale edit".into(), Some(1));
        assert!(!conflict.applied);
        assert!(conflict.conflict.is_some());
    }
}
