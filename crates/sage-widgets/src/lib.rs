use chrono::{DateTime, Utc};
use regex::Regex;
use sage_core::{ThemeMode, ThemePalette};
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
        return Err(
            "Invalid widget HTML: scripts and unapproved external URLs are blocked.".to_string(),
        );
    }
    if css_re.is_match(css) || css.contains('<') {
        return Err("Invalid widget CSS: @import, expression(), markup, and external url() loads are blocked.".to_string());
    }

    Ok((html.to_string(), css.to_string()))
}

// Recognize the unmodified starter stylesheet from older releases at render time.
// Leave saved user data and any customized CSS intact.
const LEGACY_CARD_CSS: &str = ".card { border: 1px solid var(--sage-accent-border); border-radius: 10px; padding: 12px; background: rgba(25,33,31,0.9); } h4 { color: var(--sage-accent); margin: 0 0 6px; }";

/// Builds a sandboxed srcdoc HTML document with CSP and unified --sage-* CSS variables.
pub fn build_isolated_srcdoc(
    html: &str,
    css: &str,
    palette: &ThemePalette,
) -> Result<String, String> {
    let (clean_html, clean_css) = sanitize_widget_html(html, css)?;
    let clean_css = if clean_css.trim() == LEGACY_CARD_CSS {
        clean_css.replace("rgba(25,33,31,0.9)", "var(--sage-surface)")
    } else {
        clean_css
    };
    let vars = palette
        .css_vars
        .iter()
        .map(|(k, v)| format!("{k}: {v};"))
        .collect::<Vec<_>>()
        .join(" ");

    let (ink, surface) = match palette.mode {
        ThemeMode::Light => ("#101A18", "#F5F9F8"),
        ThemeMode::HighContrast => ("#FFFFFF", "#000000"),
        ThemeMode::Dark => ("#F2F7F6", "#12191D"),
    };
    Ok(format!(
        r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:;">
<style>
:root {{ {vars} --sage-text: {ink}; --sage-surface: {surface}; background: transparent; }}
* {{ box-sizing: border-box; }}
body {{
  margin: 0;
  padding: 0;
  overflow-wrap: anywhere;
  font-family: "Segoe UI Variable", "Segoe UI", system-ui, sans-serif;
  background: transparent;
  color: var(--sage-text);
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

    next.monitor = area.id.clone();
    let w = next.bounds_dip[2].clamp(220, area.width.max(220));
    let h = next.bounds_dip[3].clamp(130, area.height.max(130));
    let max_x = area.x + (area.width - w).max(0);
    let max_y = area.y + (area.height - h).max(0);
    next.bounds_dip[0] = next.bounds_dip[0].clamp(area.x, max_x);
    next.bounds_dip[1] = next.bounds_dip[1].clamp(area.y, max_y);
    next.bounds_dip[2] = w;
    next.bounds_dip[3] = h;
    next.opacity = next.opacity.clamp(0.35, 1.0);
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

/// All writes, including undo, get a new revision. An old, closed window
/// must never recreate a removed widget or overwrite newer data.
pub fn prepare_save(
    mut next: WidgetRecord,
    current: Option<&WidgetRecord>,
) -> Result<WidgetRecord, String> {
    if next.id.is_empty()
        || !next
            .id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("Invalid widget identifier.".into());
    }
    if current.map_or(0, |w| w.revision) != next.revision {
        return Err("Widget changed or was removed. Review the latest version and retry.".into());
    }
    if current.is_some_and(|w| {
        w.window.locked && (w.blocks != next.blocks || w.title != next.title || w.kind != next.kind)
    }) {
        return Err("Unlock the widget before changing its contents.".into());
    }
    for block in &next.blocks {
        if let WidgetBlock::Html { html, css, .. } = block {
            sanitize_widget_html(html, css)?;
        }
    }
    next.window.opacity = next.window.opacity.clamp(0.35, 1.);
    next.revision = next
        .revision
        .checked_add(1)
        .ok_or("Widget revision limit reached.")?;
    next.updated_at = Utc::now();
    Ok(next)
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

    pub fn forget(&mut self, id: &str) {
        self.undo_stack.remove(id);
        self.redo_stack.remove(id);
    }

    pub fn restore(
        &mut self,
        current: &WidgetRecord,
        redo: bool,
        persist: impl FnOnce(&WidgetRecord) -> Result<(), String>,
    ) -> Result<Option<WidgetRecord>, String> {
        let (from, to) = if redo {
            (&mut self.redo_stack, &mut self.undo_stack)
        } else {
            (&mut self.undo_stack, &mut self.redo_stack)
        };
        let Some(stack) = from.get_mut(&current.id) else {
            return Ok(None);
        };
        let Some(mut next) = stack.last().cloned() else {
            return Ok(None);
        };
        next.revision = current.revision;
        let next = prepare_save(next, Some(current))?;
        persist(&next)?;
        stack.pop();
        to.entry(current.id.clone())
            .or_default()
            .push(current.clone());
        Ok(Some(next))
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
    if current.window.locked || current.revision == u32::MAX {
        return UpdateOutcome {
            applied: false,
            conflict: Some("Widget locked or revision limit reached.".into()),
            widget: current.clone(),
        };
    }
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
    if current.window.locked || current.revision == u32::MAX {
        return UpdateOutcome {
            applied: false,
            conflict: Some("Widget locked or revision limit reached.".into()),
            widget: current.clone(),
        };
    }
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
    if current.window.locked || current.revision == u32::MAX {
        return UpdateOutcome {
            applied: false,
            conflict: Some("Widget locked or revision limit reached.".into()),
            widget: current.clone(),
        };
    }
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
    #[test]
    fn history_never_reuses_revisions_or_loses_a_failed_save() {
        let panel = default_study_panel();
        let mut h = WidgetHistory::default();
        let mut changed = panel.clone();
        changed.window.click_through = true;
        let changed = prepare_save(changed, Some(&panel)).unwrap();
        h.record_before_edit(&panel);
        assert!(h
            .restore(&changed, false, |_| Err("disk full".into()))
            .is_err());
        let undone = h.restore(&changed, false, |_| Ok(())).unwrap().unwrap();
        assert!(!undone.window.click_through);
        assert_eq!(undone.revision, 3);
        assert!(prepare_save(panel, Some(&undone)).is_err());
        let redone = h.restore(&undone, true, |_| Ok(())).unwrap().unwrap();
        assert!(redone.window.click_through);
        assert_eq!(redone.revision, 4);
        assert!(prepare_save(redone.clone(), None).is_err());
        h.forget(&redone.id);
        assert!(h.restore(&redone, false, |_| Ok(())).unwrap().is_none());
    }

    #[test]
    fn locked_panel_refuses_edits_and_toggles() {
        let mut w = default_study_panel();
        w.window.locked = true;
        let mut edited = w.clone();
        edited.blocks.clear();
        assert!(prepare_save(edited, Some(&w)).is_err());
        let mut unlocked = w.clone();
        unlocked.window.locked = false;
        assert!(prepare_save(unlocked, Some(&w)).is_ok());
        assert!(!toggle_checklist_item(&w, "tasks", 0, Some(1)).applied);
        assert!(!update_text_block(&w, "memo", "X".into(), Some(1)).applied);
        assert!(!update_checklist_item(&w, "tasks", 0, "X".into(), Some(1)).applied);
    }

    #[test]
    fn custom_cards_have_a_transparent_canvas_and_theme_ink() {
        let p = derive_palette("#58B994", ThemeMode::Light, 1);
        let doc = build_isolated_srcdoc("Hello", "", &p).unwrap();
        assert!(doc.contains("background: transparent"));
        assert!(doc.contains("padding: 0;"));
        let legacy = build_isolated_srcdoc("Card", LEGACY_CARD_CSS, &p).unwrap();
        assert!(legacy.contains("background: var(--sage-surface)"));
        let custom = ".card { background: rgba(25,33,31,0.9); }";
        assert!(build_isolated_srcdoc("Card", custom, &p)
            .unwrap()
            .contains(custom));
        assert!(doc.contains("--sage-text: #101A18"));
        assert!(build_isolated_srcdoc("Hello", "</style><meta>", &p).is_err());
    }
}
