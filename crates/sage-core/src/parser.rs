use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LocalIntent {
    DateTime,
    SystemStatus,
    Calculate { expression: String },
    InvalidTimer,
    StartTimer { label: String, duration_secs: u64, note_text: Option<String> },
    StartStopwatch { label: String },
    StartPomodoro { focus_mins: u32, break_mins: u32 },
    StartEyeCareTimer { enabled: bool },
    SetTimerPillsHidden { hidden: bool },
    ManageTimersBulk { action: String },
    StopAllTimers,
    SaveNote { filename: String, content: String },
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

    // Explicit commands take priority over keywords in their arguments.
    let command = lower.split_whitespace().next().unwrap_or_default();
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
    if let Some(rest) = lower
        .strip_prefix("/open ")
        .or_else(|| lower.strip_prefix("open "))
    {
        let target = raw[raw.len() - rest.len()..].trim();
        let normalized = rest.trim();
        let host = normalized.split(['/', '?', '#']).next().unwrap_or_default();
        let executable = normalized.ends_with(".exe") || normalized.ends_with(".lnk");
        if normalized.starts_with("http://")
            || normalized.starts_with("https://")
            || (!executable
                && host.contains('.')
                && !host.contains([' ', '\\', '@'])
                && !host.starts_with('.')
                && !host.ends_with('.'))
        {
            return LocalIntent::OpenWebsite {
                target: target.to_string(),
            };
        }
        return LocalIntent::OpenApplication {
            name: target.to_string(),
        };
    }
    if command == "/widget" {
        return LocalIntent::CreateWidgetPrompt { description: raw.to_string() };
    }
    if command == "/timer" {
        return timer_intent(raw, &lower);
    }
    if command == "/stopwatch" {
        let name = raw[command.len()..].trim();
        return LocalIntent::StartStopwatch {
            label: if name.is_empty() { "Stopwatch" } else { name }.to_string(),
        };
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
    if looks_like_math(raw) && raw.chars().any(|c| "+-*/^%×÷".contains(c) || c == '(') {
        return LocalIntent::Calculate {
            expression: raw.trim_end_matches('?').trim().to_string(),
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

    if lower.contains("hide timer") || lower.contains("hide pills") || lower == "/hide-timers" {
        return LocalIntent::SetTimerPillsHidden { hidden: true };
    }
    if lower.contains("show timer") || lower.contains("show pills") || lower == "/show-timers" {
        return LocalIntent::SetTimerPillsHidden { hidden: false };
    }

    if lower.contains("20-20-20")
        || lower.contains("20 20 20")
        || lower.contains("eye break")
        || lower.contains("eye care")
        || lower.starts_with("/202020")
        || lower.starts_with("/eyecare")
    {
        let disable = lower.contains("stop")
            || lower.contains("disable")
            || lower.contains("turn off")
            || lower.contains("off");
        return LocalIntent::StartEyeCareTimer { enabled: !disable };
    }

    if lower == "stop all timers" || lower == "/stop-timers" {
        return LocalIntent::StopAllTimers;
    }
    if lower == "pause all timers" || lower == "pause timers" {
        return LocalIntent::ManageTimersBulk {
            action: "pause_all".to_string(),
        };
    }
    if lower == "resume all timers" || lower == "resume timers" {
        return LocalIntent::ManageTimersBulk {
            action: "resume_all".to_string(),
        };
    }

    if lower == "stopwatch" || lower.contains("start a stopwatch") || lower.contains("start stopwatch") {
        return LocalIntent::StartStopwatch { label: "Stopwatch".into() };
    }
    if lower.starts_with("/pomodoro") || lower.contains("pomodoro") {
        let (focus, brk) = parse_pomodoro_mins(&lower).unwrap_or((25, 5));
        return LocalIntent::StartPomodoro {
            focus_mins: focus.clamp(1, 180),
            break_mins: brk.clamp(1, 60),
        };
    }

    if lower.contains("timer") && (lower.contains("start") || lower.contains("set")) {
        return timer_intent(raw, &lower);
    }

    if lower.split_whitespace().any(|word| word == "mute") && !lower.contains("unmute") {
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

    if lower.contains("floating") && lower.contains("panel") {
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
            || "+-*/^%×÷().,".contains(c)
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

fn timer_intent(raw: &str, lower: &str) -> LocalIntent {
    let note_text = extract_note_clause(raw);
    let duration = lower.split("note:").next().unwrap_or(lower)
        .split("save my plan:").next().unwrap_or(lower);
    let Some(duration_secs) = parse_duration_secs(duration) else {
        return LocalIntent::InvalidTimer;
    };
    LocalIntent::StartTimer {
        label: if note_text.is_some() { "Focus session" } else { "Timer" }.into(),
        duration_secs,
        note_text,
    }
}

fn parse_duration_secs(input: &str) -> Option<u64> {
    let input = input.trim();
    if input == "/timer" {
        return Some(25 * 60);
    }
    let start = input.find(|c: char| c.is_ascii_digit())?;
    if input.starts_with("/timer") && input[..start].trim() != "/timer" {
        return None;
    }
    if input[..start].ends_with(['-', '.']) {
        return None;
    }
    let mut rest = &input[start..];
    let mut total = 0u64;
    loop {
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let count = rest[..end].parse::<u64>().ok()?;
        rest = rest[end..].trim_start().trim_start_matches('-').trim_start();
        let end = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
        let unit = &rest[..end];
        let factor = match unit {
            "s" | "sec" | "secs" | "second" | "seconds" => 1,
            "m" | "min" | "mins" | "minute" | "minutes" => 60,
            "h" | "hr" | "hrs" | "hour" | "hours" => 3600,
            "" if input.starts_with("/timer") && total == 0 && rest.is_empty() => 60,
            "and" if input.starts_with("/timer") && total == 0 => 60,
            _ => return None,
        };
        total = total.checked_add(count.checked_mul(factor)?)?;
        rest = rest[end..].trim_start_matches([',', ' ']);
        if rest.starts_with([':', '-', '.']) && rest.len() > 1 {
            return None;
        }
        rest = rest.strip_prefix("and ").unwrap_or(rest).trim_start();
        if !rest.starts_with(|c: char| c.is_ascii_digit()) {
            break;
        }
    }
    (total > 0).then_some(total)
}

fn parse_pomodoro_mins(lower: &str) -> Option<(u32, u32)> {
    let nums: Vec<u32> = lower
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u32>().ok())
        .collect();
    match nums.as_slice() {
        [focus, brk, ..] if *focus > 0 && *brk > 0 => Some((*focus, *brk)),
        [focus] if *focus > 0 => Some((*focus, 5)),
        _ => None,
    }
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
    fn open_routes_app_names_and_domains_consistently() {
        for prefix in ["open ", "/open "] {
            for app in ["Notepad.EXE", "My app.lnk"] {
                assert_eq!(
                    parse_local_intent(&format!("{prefix}{app}")),
                    LocalIntent::OpenApplication { name: app.into() }
                );
            }
            for url in ["HTTPS://example.org/File.exe", "example.org/Timer?start=1"] {
                assert_eq!(
                    parse_local_intent(&format!("{prefix}{url}")),
                    LocalIntent::OpenWebsite { target: url.into() }
                );
            }
        }
    }

    #[test]
    fn timer_units_and_rejected_durations() {
        for (input, expected) in [
            ("/timer 10m", 600), ("/timer 30s", 30), ("/timer 2", 120),
            ("/timer 1h30m", 5400), ("set a timer for 1 minute and 5 seconds", 65),
            ("/timer 10m note: read for 2 hours", 600), ("/timer", 1500),
        ] {
            assert!(matches!(parse_local_intent(input), LocalIntent::StartTimer {duration_secs, ..} if duration_secs == expected), "{input}");
        }
        for input in ["/timer 10x", "/timer 1:30", "/timer 1h -5m", "/timer -1m", "/timer 0s", "/timer 1.5m", "/timer 18446744073709551615h"] {
            assert_eq!(parse_local_intent(input), LocalIntent::InvalidTimer);
        }
    }

    #[test]
    fn command_text_is_not_a_second_command() {
        assert!(matches!(parse_local_intent("/note start a 10 minute timer for eye care"), LocalIntent::SaveNote { .. }));
        assert!(matches!(parse_local_intent("/search current time"), LocalIntent::WebSearch { .. }));
        assert!(matches!(parse_local_intent("commute"), LocalIntent::ModelQuery { .. }));
        assert_eq!(parse_local_intent("2 × 3?"), LocalIntent::Calculate { expression: "2 × 3".into() });
    }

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
    fn parses_eye_care_pomodoro_stopwatch_and_pills() {
        assert_eq!(
            parse_local_intent("Turn on strict 20-20-20 eye care"),
            LocalIntent::StartEyeCareTimer { enabled: true }
        );
        assert_eq!(
            parse_local_intent("disable 20-20-20"),
            LocalIntent::StartEyeCareTimer { enabled: false }
        );
        assert_eq!(
            parse_local_intent("/pomodoro 50/10"),
            LocalIntent::StartPomodoro { focus_mins: 50, break_mins: 10 }
        );
        assert_eq!(
            parse_local_intent("/stopwatch Deep work"),
            LocalIntent::StartStopwatch { label: "Deep work".to_string() }
        );
        assert_eq!(
            parse_local_intent("hide timer pills"),
            LocalIntent::SetTimerPillsHidden { hidden: true }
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
