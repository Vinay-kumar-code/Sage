use sage_core::VoiceState;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioAssetStatus {
    pub id: String,
    pub label: String,
    pub kind: String, // "wake" | "stt" | "tts"
    pub installed: bool,
    pub local: bool,
    pub size_mb: u32,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioPipelineStatus {
    pub state: VoiceState,
    pub muted: bool,
    pub ptt_held: bool,
    pub wake_enabled: bool,
    pub wake_model_ready: bool,
    pub capture_active: bool,
    pub speaking_active: bool,
    pub selected_input: Option<String>,
    pub available_inputs: Vec<String>,
    pub assets: Vec<AudioAssetStatus>,
}

impl Default for AudioPipelineStatus {
    fn default() -> Self {
        Self {
            state: VoiceState::Ready,
            muted: false,
            ptt_held: false,
            wake_enabled: false,
            wake_model_ready: false,
            capture_active: false,
            speaking_active: false,
            selected_input: None,
            available_inputs: vec!["Default System Microphone".to_string()],
            assets: vec![
                AudioAssetStatus {
                    id: "wake-hey-sage".to_string(),
                    label: "\"Hey Sage\" wake detector".to_string(),
                    kind: "wake".to_string(),
                    installed: false,
                    local: true,
                    size_mb: 12,
                    note: "Requires a validated \"Hey Sage\" ONNX model (does not rename legacy Jarvis models).".to_string(),
                },
                AudioAssetStatus {
                    id: "stt-offline".to_string(),
                    label: "Offline transcription model".to_string(),
                    kind: "stt".to_string(),
                    installed: false,
                    local: true,
                    size_mb: 145,
                    note: "Optional downloadable offline speech-to-text model; typing remains available.".to_string(),
                },
                AudioAssetStatus {
                    id: "tts-sapi".to_string(),
                    label: "Windows SAPI speech".to_string(),
                    kind: "tts".to_string(),
                    installed: cfg!(windows),
                    local: true,
                    size_mb: 0,
                    note: if cfg!(windows) {
                        "Uses built-in Windows offline speech synthesis.".to_string()
                    } else {
                        "Available on Windows 11 builds.".to_string()
                    },
                },
            ],
        }
    }
}

impl AudioPipelineStatus {
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        if muted {
            self.capture_active = false;
            self.ptt_held = false;
            if self.state == VoiceState::Listening {
                self.state = VoiceState::Ready;
            }
        }
    }

    pub fn start_ptt(&mut self) -> Result<(), String> {
        if self.muted {
            return Err("Microphone is muted. Unmute before using push-to-talk.".to_string());
        }
        self.ptt_held = true;
        self.capture_active = true;
        // Interruption clears queued playback when the user speaks.
        self.speaking_active = false;
        self.state = VoiceState::Listening;
        Ok(())
    }

    pub fn release_ptt(&mut self) {
        self.ptt_held = false;
        self.capture_active = false;
        if self.state == VoiceState::Listening {
            self.state = VoiceState::Ready;
        }
    }

    pub fn stop_speech(&mut self) {
        self.speaking_active = false;
        self.capture_active = false;
        self.ptt_held = false;
        if matches!(self.state, VoiceState::Speaking | VoiceState::Listening) {
            self.state = VoiceState::Ready;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mute_prevents_capture_and_ptt() {
        let mut audio = AudioPipelineStatus::default();
        audio.set_muted(true);
        assert!(audio.start_ptt().is_err());
        assert!(!audio.capture_active);
    }

    #[test]
    fn ptt_interrupts_playback() {
        let mut audio = AudioPipelineStatus {
            speaking_active: true,
            state: VoiceState::Speaking,
            ..AudioPipelineStatus::default()
        };
        audio.start_ptt().unwrap();
        assert!(!audio.speaking_active);
        assert_eq!(audio.state, VoiceState::Listening);
    }
}

/// 16 kHz mono PCM. Require at least 100 ms of sound before accepting text.
#[derive(Default)]
pub struct SpeechGate {
    audible: usize,
    quiet: usize,
}
impl SpeechGate {
    pub fn push(&mut self, pcm: &[u8]) {
        let samples = pcm.len() / 2;
        if samples == 0 {
            return;
        }
        let energy = pcm
            .chunks_exact(2)
            .map(|v| i64::from(i16::from_le_bytes([v[0], v[1]])).pow(2))
            .sum::<i64>();
        if energy > samples as i64 * 180 * 180 {
            self.audible += samples;
            self.quiet = 0;
        } else {
            self.quiet += samples;
        }
    }
    pub fn heard(&self) -> bool {
        self.audible >= 1600
    }
    pub fn should_finish(&self, ms: u32) -> bool {
        self.heard() && ms > 0 && self.quiet >= ms.clamp(500, 30000) as usize * 16
    }
}

#[derive(Default)]
pub struct Transcript {
    finalized: String,
    current_segment: String,
    interim: String,
    fallback: String,
}

fn tokenize_words(s: &str) -> Vec<&str> {
    s.split_whitespace().collect()
}

fn normalize_word(w: &str) -> String {
    // Strip punctuation while preserving Indic/Unicode combining marks (e.g., vowel matras).
    w.trim_matches(|c: char| {
        c.is_ascii_punctuation()
            || matches!(
                c,
                '।' | '॥' | '“' | '”' | '‘' | '’' | '…' | '—' | '–' | '。' | '、' | '！' | '？' | '，'
            )
    })
    .to_lowercase()
}

fn has_similar_prefix(base_words: &[&str], cand_words: &[&str]) -> bool {
    if base_words.is_empty() || cand_words.len() < base_words.len() {
        return false;
    }
    let norm_base: Vec<String> = base_words.iter().map(|w| normalize_word(w)).collect();
    let norm_cand: Vec<String> = cand_words.iter().map(|w| normalize_word(w)).collect();

    if norm_base
        .iter()
        .zip(norm_cand.iter())
        .all(|(b, c)| !b.is_empty() && b == c)
    {
        return true;
    }

    // Revision-tolerant ordered prefix match for longer cumulative snapshots (>= 4 words):
    // handles minor insertions/revisions like "make few" -> "make a few" without risking
    // dropping genuinely different sentences.
    if norm_base.len() >= 4
        && !norm_base[0].is_empty()
        && norm_base[0] == norm_cand[0]
        && (norm_base[1] == norm_cand[1] || norm_base[1] == norm_cand[2])
    {
        let mut ci = 0usize;
        let mut matched = 0usize;
        let max_scan = (norm_base.len() + 3).min(norm_cand.len());
        for bw in &norm_base {
            if bw.is_empty() {
                continue;
            }
            let look_end = (ci + 3).min(max_scan);
            if let Some(rel) = norm_cand[ci..look_end].iter().position(|cw| cw == bw) {
                matched += 1;
                ci += rel + 1;
            }
        }
        if matched * 100 >= norm_base.len() * 85 {
            return true;
        }
    }
    false
}

/// Returns the byte offset into `incoming` after the longest word-aligned overlap (>= 2 words)
/// between the suffix of `existing` and prefix of `incoming`.
fn suffix_prefix_overlap_bytes(existing: &str, incoming: &str) -> Option<usize> {
    let ex_words: Vec<&str> = tokenize_words(existing);
    if ex_words.is_empty() {
        return None;
    }
    let mut in_spans: Vec<(usize, usize, String)> = Vec::new();
    let mut pos = 0usize;
    for part in incoming.split_whitespace() {
        if let Some(rel) = incoming[pos..].find(part) {
            let start = pos + rel;
            let end = start + part.len();
            in_spans.push((start, end, normalize_word(part)));
            pos = end;
        }
    }
    let max_k = ex_words.len().min(in_spans.len());
    for k in (2..=max_k).rev() {
        let ex_tail = &ex_words[ex_words.len() - k..];
        let matched = ex_tail
            .iter()
            .zip(in_spans.iter().take(k))
            .all(|(ew, (_, _, iw))| {
                let ne = normalize_word(ew);
                !ne.is_empty() && ne == *iw
            });
        if matched {
            return Some(in_spans[k - 1].1);
        }
    }
    None
}

fn append_spaced(dst: &mut String, piece: &str, translate: bool) {
    if piece.is_empty() {
        return;
    }
    if !translate
        && !dst.is_empty()
        && !piece.starts_with([' ', ',', '.', '!', '?', ':', ';', '\n'])
        && !dst.ends_with(char::is_whitespace)
    {
        dst.push(' ');
    }
    dst.push_str(piece);
}

fn join_segments(a: &str, b: &str) -> String {
    let ta = a.trim();
    let tb = b.trim();
    if ta.is_empty() {
        tb.to_string()
    } else if tb.is_empty() {
        ta.to_string()
    } else {
        let mut out = ta.to_string();
        append_spaced(&mut out, tb, false);
        out
    }
}

impl Transcript {
    fn committed_combined(&self) -> String {
        join_segments(&self.finalized, &self.current_segment)
    }

    pub fn finish_turn(&mut self) {
        if !self.current_segment.trim().is_empty() {
            let seg = std::mem::take(&mut self.current_segment);
            if self.finalized.trim().is_empty() {
                self.finalized = seg.trim().to_string();
            } else {
                append_spaced(&mut self.finalized, seg.trim(), false);
            }
        }
        self.interim.clear();
    }

    fn push_final_chunk(&mut self, raw: &str, translate: bool) {
        let s_trimmed = raw.trim();
        if s_trimmed.is_empty() {
            return;
        }
        let s_words = tokenize_words(s_trimmed);
        let full = self.committed_combined();
        let full_words = tokenize_words(&full);

        // 1. Check against the entire committed session first (handles whole-session cumulative snapshots).
        if !full_words.is_empty() {
            if has_similar_prefix(&full_words, &s_words) {
                self.finalized.clear();
                self.current_segment = s_trimmed.to_string();
                return;
            }
            // Ignore stale shorter cumulative snapshots that already appear as a prefix of committed text.
            if s_words.len() >= 3
                && s_words.len() <= full_words.len()
                && has_similar_prefix(&s_words, &full_words)
            {
                return;
            }
            // Ignore exact repeated suffix sentence emitted twice by Gemini Live.
            if s_words.len() >= 3 && full_words.len() >= s_words.len() {
                let tail = &full_words[full_words.len() - s_words.len()..];
                if has_similar_prefix(tail, &s_words) {
                    return;
                }
            }
        }

        // 2. Check against the current turn segment (handles per-turn cumulative snapshots).
        let seg_trimmed = self.current_segment.trim();
        let seg_words = tokenize_words(seg_trimmed);
        if !seg_words.is_empty() {
            if has_similar_prefix(&seg_words, &s_words) {
                self.current_segment = s_trimmed.to_string();
                return;
            }
            if s_words.len() >= 3
                && s_words.len() <= seg_words.len()
                && has_similar_prefix(&s_words, &seg_words)
            {
                return;
            }
        }

        // 3. Deduplicate word-aligned suffix-prefix overlap (sliding window).
        if let Some(cut) = suffix_prefix_overlap_bytes(&full, raw) {
            let tail = &raw[cut..];
            if tail.trim().is_empty() {
                return;
            }
            if translate {
                self.current_segment.push_str(tail);
            } else {
                append_spaced(&mut self.current_segment, tail.trim_start(), false);
            }
            return;
        }

        // 4. Normal incremental delta chunk or new utterance.
        if translate && self.current_segment.is_empty() && !self.finalized.is_empty() {
            append_spaced(&mut self.current_segment, s_trimmed, false);
        } else {
            append_spaced(&mut self.current_segment, raw, translate);
        }
    }

    pub fn update(&mut self, content: &serde_json::Value, translate: bool) -> String {
        let (final_key, interim_key) = if translate {
            ("outputTranscription", "interimOutputTranscription")
        } else {
            ("inputTranscription", "interimInputTranscription")
        };
        if let Some(parts) = content["modelTurn"]["parts"].as_array() {
            for p in parts.iter().filter(|p| p["thought"] != true) {
                let txt = p["text"].as_str().unwrap_or_default();
                if txt.is_empty() {
                    continue;
                }
                let trimmed = txt.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let fb_words = tokenize_words(&self.fallback);
                let txt_words = tokenize_words(trimmed);
                if !fb_words.is_empty() && has_similar_prefix(&fb_words, &txt_words) {
                    self.fallback = trimmed.to_string();
                } else if !fb_words.is_empty()
                    && txt_words.len() >= 3
                    && txt_words.len() <= fb_words.len()
                    && has_similar_prefix(&txt_words, &fb_words)
                {
                    continue;
                } else if let Some(cut) = suffix_prefix_overlap_bytes(&self.fallback, txt) {
                    let tail = &txt[cut..];
                    if !tail.trim().is_empty() {
                        if translate {
                            self.fallback.push_str(tail);
                        } else {
                            append_spaced(&mut self.fallback, tail.trim_start(), false);
                        }
                    }
                } else if !self.fallback.trim().is_empty()
                    && trimmed.starts_with(self.fallback.trim())
                {
                    self.fallback = txt.to_string();
                } else {
                    append_spaced(&mut self.fallback, txt, translate);
                }
            }
        }
        if let Some(s) = content[final_key]["text"]
            .as_str()
            .filter(|s| !s.is_empty())
        {
            self.push_final_chunk(s, translate);
            self.interim.clear();
        } else if let Some(s) = content[interim_key]["text"].as_str() {
            self.interim = s.to_owned();
        }
        if content["turnComplete"].as_bool() == Some(true)
            || content["generationComplete"].as_bool() == Some(true)
        {
            self.finish_turn();
        }
        let base = self.text();
        let preview = if self.interim.trim().is_empty() {
            base
        } else {
            let mut combined = base;
            // Avoid duplicating interim text if interim repeats the tail of committed text.
            let it = self.interim.trim();
            if combined.is_empty() || has_similar_prefix(&tokenize_words(&combined), &tokenize_words(it)) {
                combined = it.to_string();
            } else if let Some(cut) = suffix_prefix_overlap_bytes(&combined, it) {
                let tail = it[cut..].trim_start();
                if !tail.is_empty() {
                    append_spaced(&mut combined, tail, false);
                }
            } else {
                append_spaced(&mut combined, it, false);
            }
            combined
        };
        preview.trim().to_string()
    }

    pub fn text(&self) -> String {
        let combined = self.committed_combined();
        if combined.trim().is_empty() {
            self.fallback.trim().to_string()
        } else {
            combined.trim().to_string()
        }
    }
}
#[cfg(test)]
mod dictation_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn silence_is_never_a_transcript() {
        let mut gate = SpeechGate::default();
        gate.push(&[0; 32000]);
        assert!(!gate.heard());
        gate.push(&[12; 3200]);
        assert!(gate.heard());
        assert!(!gate.should_finish(500));
        gate.push(&[0; 16000]);
        assert!(gate.should_finish(500));
        assert!(!gate.should_finish(0));
    }
    #[test]
    fn only_final_text_is_inserted() {
        let mut t = Transcript::default();
        assert_eq!(
            t.update(&json!({"interimInputTranscription":{"text":"hel"}}), false),
            "hel"
        );
        assert_eq!(t.text(), "");
        for s in ["Hello", "world", "!"] {
            t.update(&json!({"inputTranscription":{"text":s}}), false);
        }
        assert_eq!(t.text(), "Hello world!");
        let mut t = Transcript::default();
        t.update(
            &json!({"inputTranscription":{"text":"hello"},"outputTranscription":{"text":"hola"}}),
            true,
        );
        assert_eq!(t.text(), "hola");
    }

    #[test]
    fn deduplicates_cumulative_gemini_dictation_snapshots() {
        let mut t = Transcript::default();
        let c1 = "I just want to have few improvements in this project.";
        let c2 = "I just want to have few improvements in this project. What I want you to do is see all my habits and make a list of rules and a list of habits so that I can have a clear breakdown of rules and habits such that I create a new.";
        let c3 = "I just want to have few improvements in this project. What I want you to do is see all my habits and make a list of rules and a list of habits so that I can have a clear breakdown of rules and habits such that I create a new. Sidebar tab for rules such that if I complete all those rules I get a single XP award instead of getting.";
        let c4 = "Instead of saving them as a habit under habits.";

        t.update(&json!({"inputTranscription":{"text": c1}}), false);
        // Simulate exact repeat frame
        t.update(&json!({"inputTranscription":{"text": c1}}), false);
        t.update(&json!({"inputTranscription":{"text": c2}}), false);
        t.update(&json!({"inputTranscription":{"text": c3}}), false);
        // Simulate stale shorter prefix frame
        t.update(&json!({"inputTranscription":{"text": c2}}), false);
        // Simulate turn boundary and fresh sentence
        t.update(&json!({"turnComplete": true}), false);
        t.update(&json!({"inputTranscription":{"text": c4}}), false);

        assert_eq!(t.text(), format!("{c3} {c4}"));
        assert_eq!(t.text().matches("I just want to have few improvements").count(), 1);
    }

    #[test]
    fn deduplicates_overlapping_and_revised_chunks() {
        let mut t = Transcript::default();
        t.update(&json!({"inputTranscription":{"text":"Please open the settings page"}}), false);
        t.update(&json!({"inputTranscription":{"text":"the settings page and check the theme."}}), false);
        assert_eq!(t.text(), "Please open the settings page and check the theme.");

        let mut revised = Transcript::default();
        revised.update(&json!({"inputTranscription":{"text":"I want to make few improvements in this app"}}), false);
        revised.update(&json!({"inputTranscription":{"text":"I want to make a few improvements in this app right now."}}), false);
        assert_eq!(revised.text(), "I want to make a few improvements in this app right now.");
    }

    #[test]
    fn deduplicates_mixed_cumulative_and_preserves_unicode_marks() {
        let mut t = Transcript::default();
        let a = "I just want to have few improvements in this project.";
        let b = "What I want you to do is see all my habits and make a list of rules and a list of habits so that I can have a clear breakdown of rules and habits such that I create a new.";
        let c = "Sidebar tab for rules such that if I complete all those rules I get a single XP award instead of getting.";
        let d = "Instead of saving them as a habit under habits.";

        // Pattern matching real FlowType/Gemini Live duplication: A, A+B, C, A+B+C, D
        t.update(&json!({"inputTranscription":{"text": a}}), false);
        t.update(&json!({"inputTranscription":{"text": format!("{a} {b}")}}), false);
        t.update(&json!({"inputTranscription":{"text": c}}), false);
        t.update(&json!({"inputTranscription":{"text": format!("{a} {b} {c}")}}), false);
        t.update(&json!({"inputTranscription":{"text": d}}), false);

        assert_eq!(t.text(), format!("{a} {b} {c} {d}"));
        assert_eq!(t.text().matches("I just want to have few improvements").count(), 1);
        assert_eq!(t.text().matches("Sidebar tab for rules").count(), 1);

        // Distinct Telugu words differing only by a trailing combining vowel mark must stay distinct.
        assert_ne!(normalize_word("క"), normalize_word("కి"));
        assert_eq!(normalize_word("నమస్కారం।"), normalize_word("నమస్కారం"));
    }

    #[test]
    fn live_translate_ignores_pcm_audio_and_keeps_spaced_output_transcription() {
        let mut t = Transcript::default();
        // Source transcript and 24 kHz PCM inline audio chunks must not leak into translated text.
        t.update(
            &json!({
                "inputTranscription": {"text": "Hello how are you", "languageCode": "en"},
                "modelTurn": {"parts": [{"inlineData": {"mimeType": "audio/pcm;rate=24000", "data": "AAAA"}}]}
            }),
            true,
        );
        assert_eq!(t.text(), "");

        t.update(
            &json!({
                "outputTranscription": {"text": "Hola,", "languageCode": "es"},
                "modelTurn": {"parts": [{"inlineData": {"mimeType": "audio/pcm;rate=24000", "data": "BBBB"}}]}
            }),
            true,
        );
        t.update(
            &json!({"outputTranscription": {"text": " cómo estás?", "languageCode": "es"}}),
            true,
        );
        assert_eq!(t.text(), "Hola, cómo estás?");

        // Overlapping translated chunk must preserve the space after the matched overlap.
        let mut overlap = Transcript::default();
        overlap.update(&json!({"outputTranscription": {"text": "Please open the settings page"}}), true);
        overlap.update(&json!({"outputTranscription": {"text": "the settings page and save."}}), true);
        assert_eq!(overlap.text(), "Please open the settings page and save.");
    }

    #[test]
    fn dictation_accepts_model_turn_text_fallback_with_spacing_and_dedup() {
        let mut t = Transcript::default();
        t.update(
            &json!({
                "modelTurn": {
                    "parts": [
                        {"text": "internal reasoning", "thought": true},
                        {"inlineData": {"mimeType": "audio/pcm;rate=24000", "data": "AAAA"}},
                        {"text": "Open the settings"}
                    ]
                }
            }),
            false,
        );
        t.update(
            &json!({"modelTurn": {"parts": [{"text": "page now."}]}}),
            false,
        );
        // Repeated cumulative chunk must not duplicate.
        t.update(
            &json!({"modelTurn": {"parts": [{"text": "Open the settings page now."}]}}),
            false,
        );
        assert_eq!(t.text(), "Open the settings page now.");

        // If inputTranscription is present, it takes precedence over modelTurn fallback.
        let mut both = Transcript::default();
        both.update(
            &json!({
                "inputTranscription": {"text": "Hello world."},
                "modelTurn": {"parts": [{"text": "Hello world."}]}
            }),
            false,
        );
        assert_eq!(both.text(), "Hello world.");
    }
}
