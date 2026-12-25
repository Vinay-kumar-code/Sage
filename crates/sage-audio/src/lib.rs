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
        let mut audio = AudioPipelineStatus::default();
        audio.speaking_active = true;
        audio.state = VoiceState::Speaking;
        audio.start_ptt().unwrap();
        assert!(!audio.speaking_active);
        assert_eq!(audio.state, VoiceState::Listening);
    }
}
