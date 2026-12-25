use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LocalIntent {
    DateTime,
    SystemStatus,
    Calculate { expression: String },
    StartTimer { label: String, duration_secs: u64, note_text: Option<String> },
    StartStopwatch { label: String },
    StartPomodoro { focus_mins: u32, break_mins: u32 },
    StopAllTimers,
    SaveNote { filename: String, content: String },
    OpenStrictEyeCareSettings,
    WebSearch { query: String },
    Weather { location: String },
    Wikipedia { topic: String },
    OpenWebsite { target: String },
    OpenApplication { name: String },
    MediaControl { action: String, value: Option<u8> },
    CreateWidgetPrompt { description: String },
    StopAllControl,
    Help,
    ModelQuery { prompt: String },
}

pub fn parse_local_intent(input: &str) -> LocalIntent {
    let raw = input.trim();
    let lower = raw.to_ascii_lowercase();

    if lower.is_empty() || lower == "/help" || lower == "help" {
        return LocalIntent::Help;
    }

    if lower == "/stop" || lower == "stop" || lower == "emergency stop" {
        return LocalIntent::StopAllControl;
    }

    if lower.starts_with("/calc ") {
        return LocalIntent::Calculate {
            expression: raw[6..].trim().to_string(),
        };
    }
    if lower.starts_with("calculate ") {
        return LocalIntent::Calculate {
            expression: raw[10..].trim().to_string(),
        };
    }
    if lower.starts_with("what is ") && looks_like_math(&raw[8..]) {
        return LocalIntent::Calculate {
            expression: raw[8..].trim_end_matches('?').trim().to_string(),
        };
    }
    if looks_like_math(raw) && raw.chars().any(|c| "+-*/^%".contains(c) || c == '(') {
        return LocalIntent::Calculate {
            expression: raw.to_string(),
        };
    }

    if lower == "/time"
        || lower.contains("what time is it")
        || lower.contains("current date")
        || lower.contains("current time")
        || lower == "date"
        || lower == "time"
    {
        return LocalIntent::DateTime;
    }

    if lower == "/status"
        || lower.contains("system status")
        || lower.contains("cpu and ram")
        || lower.contains("battery status")
    {
        return LocalIntent::SystemStatus;
    }

    if lower.contains("20-20-20")
        || lower.contains("strict eye break")
        || lower.contains("eye care")
    {
        return LocalIntent::OpenStrictEyeCareSettings;
    }

    if lower == "stop all timers" || lower == "/stop-timers" {
        return LocalIntent::StopAllTimers;
    }

    if lower.starts_with("/stopwatch") || lower.contains("start a stopwatch") || lower == "start stopwatch" {
        return LocalIntent::StartStopwatch {
            label: "Stopwatch".to_string(),
        };
    }

    if lower.starts_with("/pomodoro") || lower.contains("pomodoro") {
        let focus = extract_number_before(&lower, "focus").unwrap_or(25) as u32;
        return LocalIntent::StartPomodoro {
            focus_mins: focus.clamp(1, 180),
            break_mins: 5,
        };
    }

    if lower.starts_with("/timer") || (lower.contains("timer") && (lower.contains("start") || lower.contains("set"))) {
        let secs = parse_duration_secs(&lower).unwrap_or(25 * 60);
        let note_text = extract_note_clause(raw);
        let label = if note_text.is_some() {
            "Focus session".to_string()
        } else {
            "Timer".to_string()
        };
        return LocalIntent::StartTimer {
            label,
            duration_secs: secs,
            note_text,
        };
    }

    if lower.starts_with("/note ") {
        return LocalIntent::SaveNote {
            filename: "Focus.md".to_string(),
            content: raw[6..].trim().to_string(),
        };
    }

    if lower.starts_with("/search ") {
        return LocalIntent::WebSearch {
            query: raw[8..].trim().to_string(),
        };
    }
    if lower.starts_with("/weather ") {
        return LocalIntent::Weather {
            location: raw[9..].trim().to_string(),
        };
    }
    if lower.starts_with("/wiki ") {
        return LocalIntent::Wikipedia {
            topic: raw[6..].trim().to_string(),
        };
    }
    if lower.starts_with("/open ") {
        let target = raw[6..].trim().to_string();
        if target.starts_with("http://") || target.starts_with("https://") || target.contains('.') {
            return LocalIntent::OpenWebsite { target };
        }
        return LocalIntent::OpenApplication { name: target };
    }
    if lower.starts_with("open ") {
        let target = raw[5..].trim().to_string();
        if target.starts_with("http://") || target.starts_with("https://") {
            return LocalIntent::OpenWebsite { target };
        }
        return LocalIntent::OpenApplication { name: target };
    }

    if lower.contains("mute") && !lower.contains("unmute") {
        return LocalIntent::MediaControl {
            action: "mute".to_string(),
            value: None,
        };
    }
    if lower.contains("volume up") {
        return LocalIntent::MediaControl {
            action: "volume_up".to_string(),
            value: None,
        };
    }
    if lower.contains("volume down") {
        return LocalIntent::MediaControl {
            action: "volume_down".to_string(),
            value: None,
        };
    }

    if lower.starts_with("/widget ") || (lower.contains("floating") && lower.contains("panel")) {
        return LocalIntent::CreateWidgetPrompt {
            description: raw.to_string(),
        };
    }

    LocalIntent::ModelQuery {
        prompt: raw.to_string(),
    }
}

fn looks_like_math(s: &str) -> bool {
    let trimmed = s.trim().trim_end_matches('?');
    if trimmed.is_empty() {
        return false;
    }
    let has_digit = trimmed.chars().any(|c| c.is_ascii_digit());
    let valid_chars = trimmed.chars().all(|c| {
        c.is_ascii_digit()
            || c.is_whitespace()
            || "+-*/^%().,".contains(c)
            || c.is_ascii_alphabetic()
    });
    if !has_digit || !valid_chars {
        return false;
    }
    let words: Vec<&str> = trimmed
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| !w.is_empty())
        .collect();
    let allowed = [
        "sqrt", "abs", "sin", "cos", "tan", "asin", "acos", "atan", "ln", "log", "log10", "exp",
        "floor", "ceil", "round", "min", "max", "pow", "pi", "e",
    ];
    words
        .iter()
        .all(|w| allowed.contains(&w.to_ascii_lowercase().as_str()))
}

fn parse_duration_secs(lower: &str) -> Option<u64> {
    let tokens: Vec<&str> = lower
        .split(|c: char| c.is_whitespace() || c == '-')
        .filter(|t| !t.is_empty())
        .collect();
    for i in 0..tokens.len() {
        if let Ok(num) = tokens[i].parse::<u64>() {
            let unit = tokens.get(i + 1).copied().unwrap_or("");
            if unit.starts_with("sec") || unit == "s" {
                return Some(num);
            }
            if unit.starts_with("hour") || unit.starts_with("hr") || unit == "h" {
                return Some(num.saturating_mul(3600));
            }
            if unit.starts_with("min") || unit == "m" {
                return Some(num.saturating_mul(60));
            }
            if lower.starts_with("/timer ") {
                return Some(num.saturating_mul(60));
            }
        }
    }
    None
}

fn extract_number_before(lower: &str, _hint: &str) -> Option<u64> {
    lower
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .find_map(|s| s.parse::<u64>().ok())
}

fn extract_note_clause(raw: &str) -> Option<String> {
    let lower = raw.to_ascii_lowercase();
    for marker in ["and save my plan:", "and save note:", "save note:", "note:"] {
        if let Some(idx) = lower.find(marker) {
            let note = raw[idx + marker.len()..].trim().to_string();
            if !note.is_empty() {
                return Some(note);
            }
        }
    }
    if lower.contains("save my plan") || lower.contains("save a note") {
        // Signal that user asked to save a note without supplying text yet
        return Some(String::new());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_timer_and_note_request() {
        match parse_local_intent("Start a 25-minute timer and save my plan: Review open issues.") {
            LocalIntent::StartTimer { duration_secs, note_text, .. } => {
                assert_eq!(duration_secs, 1500);
                assert_eq!(note_text.as_deref(), Some("Review open issues."));
            }
            other => panic!("unexpected intent: {other:?}"),
        }
    }

    #[test]
    fn eye_care_redirects_to_settings_confirmation() {
        assert_eq!(
            parse_local_intent("Turn on strict 20-20-20 eye care"),
            LocalIntent::OpenStrictEyeCareSettings
        );
    }

    #[test]
    fn parses_math_expression_directly() {
        assert_eq!(
            parse_local_intent("sqrt(144) + 25 * 4"),
            LocalIntent::Calculate {
                expression: "sqrt(144) + 25 * 4".to_string()
            }
        );
    }
}
