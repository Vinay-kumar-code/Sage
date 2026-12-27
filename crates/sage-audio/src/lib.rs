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
    committed: String,
    interim: String,
    fallback: String,
}
impl Transcript {
    pub fn update(&mut self, content: &serde_json::Value, translate: bool) -> String {
        let (final_key, interim_key) = if translate {
            ("outputTranscription", "interimOutputTranscription")
        } else {
            ("inputTranscription", "interimInputTranscription")
        };
        if translate {
            if let Some(parts) = content["modelTurn"]["parts"].as_array() {
                for p in parts.iter().filter(|p| p["thought"] != true) {
                    self.fallback
                        .push_str(p["text"].as_str().unwrap_or_default());
                }
            }
        }
        if let Some(s) = content[final_key]["text"]
            .as_str()
            .filter(|s| !s.is_empty())
        {
            if !translate
                && !self.committed.is_empty()
                && !s.starts_with([' ', ',', '.', '!', '?', ':', ';', '\n'])
                && !self.committed.ends_with(char::is_whitespace)
            {
                self.committed.push(' ')
            }
            self.committed.push_str(s);
            self.interim.clear();
        } else if let Some(s) = content[interim_key]["text"].as_str() {
            self.interim = s.to_owned()
        }
        format!("{} {}", self.text(), self.interim)
            .trim()
            .to_string()
    }
    pub fn text(&self) -> &str {
        if self.committed.trim().is_empty() {
            self.fallback.trim()
        } else {
            self.committed.trim()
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
}
