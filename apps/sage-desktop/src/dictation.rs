//! A dedicated, tool-free socket. The WebView owns the microphone, Rust owns the key and target.
use crate::state::AppState;
use base64::{engine::general_purpose::STANDARD, Engine};
use futures_util::{SinkExt, StreamExt};
use sage_audio::{SpeechGate, Transcript};
use sage_models::{build_audio_stream_end_msg, build_realtime_audio_msg};
use sage_overlay::DictationStatus;
use std::{sync::Arc, time::Duration};
use tauri::{AppHandle, Emitter, State};
use tokio::{
    sync::mpsc,
    time::{timeout, Instant},
};
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;

pub struct Session {
    tx: mpsc::Sender<String>,
    finish: CancellationToken,
    pub cancel: CancellationToken,
}

fn status(app: &AppHandle, state: &AppState, phase: &str, preview: &str, message: &str) {
    let value = DictationStatus {
        phase: phase.into(),
        preview: preview.into(),
        message: message.into(),
    };
    *state.dictation_status.lock().unwrap() = value.clone();
    let _ = app.emit_to("main", "sage:dictation", &value);
    let _ = app.emit_to("compact", "sage:dictation", &value);
}

#[tauri::command]
pub fn dictation_status(state: State<'_, Arc<AppState>>) -> DictationStatus {
    state.dictation_status.lock().unwrap().clone()
}
#[tauri::command]
pub fn dictation_audio(state: State<'_, Arc<AppState>>, data: String) -> Result<(), String> {
    if state.audio.lock().unwrap().muted {
        return Ok(());
    }
    if let Some(session) = state.dictation.lock().unwrap().as_ref() {
        if !session.finish.is_cancelled() && session.tx.try_send(data).is_err() {
            session.cancel.cancel();
            return Err("Dictation could not keep up. Recording stopped.".into());
        }
    }
    Ok(())
}

#[tauri::command]
pub fn cancel_dictation(state: State<'_, Arc<AppState>>) {
    state.cancel_dictation()
}

#[tauri::command]
pub fn toggle_dictation(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    toggle(&app, state.inner())
}
pub fn toggle(app: &AppHandle, state: &Arc<AppState>) -> Result<(), String> {
    if let Some(s) = state.dictation.lock().unwrap().as_ref() {
        s.finish.cancel();
        return Ok(());
    }
    let settings = state.settings.lock().unwrap().clone();
    if settings.providers.local_only
        || state.is_eye_care_blackout()
        || state.cua.lock().unwrap().emergency_stopped
    {
        return Err("Dictation is unavailable while offline or paused.".into());
    }
    if state.live.lock().unwrap().is_some()
        || *state.voice_state.lock().unwrap() == sage_core::VoiceState::Thinking
    {
        return Err("End voice chat before dictating.".into());
    }
    if state.audio.lock().unwrap().muted {
        return Err("Unmute the microphone first.".into());
    }
    let key = state
        .store
        .get_secret("GEMINI_API_KEY")
        .filter(|k| !k.trim().is_empty())
        .ok_or("Save a Gemini key in Connections first.")?;
    let target = sage_windows::dictation_target();
    let (tx, rx) = mpsc::channel(100);
    let cancel = CancellationToken::new();
    let finish = CancellationToken::new();
    {
        let mut slot = state.dictation.lock().unwrap();
        if slot.is_some() {
            return Ok(());
        }
        *slot = Some(Session {
            tx,
            cancel: cancel.clone(),
            finish: finish.clone(),
        });
    }
    let app = app.clone();
    let state = Arc::clone(state);
    status(&app, &state, "connecting", "", "Connecting…");
    tauri::async_runtime::spawn(async move {
        let _ = crate::pills::open_compact_window(&app, false);
        let result = tokio::select! {
            biased;
            _=cancel.cancelled()=>Err("Dictation cancelled".to_string()),
            res=record(&app,&state,&key,&settings.voice,rx,finish)=>res,
        };
        let mut slot = state.dictation.lock().unwrap();
        match result {
            Ok(text) if !cancel.is_cancelled() => {
                let inserted = settings.voice.auto_insert
                    && target.is_some_and(|t| sage_cua::insert_dictation(t, &text).is_ok());
                status(
                    &app,
                    &state,
                    "done",
                    &text,
                    if inserted {
                        "Inserted"
                    } else {
                        "Ready to copy in Chat"
                    },
                );
            }
            Err(e) => status(&app, &state, "error", "", &e),
            _ => status(&app, &state, "idle", "", "Cancelled"),
        }
        *slot = None;
        drop(slot);
        crate::tray::refresh_tray_menu(&app, &state);
    });
    Ok(())
}

/// Pace translation tail silence while still receiving output. Transcribe Live may
/// never send turnComplete, so both modes have a bounded drain window.
async fn record(
    app: &AppHandle,
    state: &AppState,
    key: &str,
    voice: &sage_core::VoiceSettings,
    mut rx: mpsc::Receiver<String>,
    finish: CancellationToken,
) -> Result<String, String> {
    let session = tokio::select! {
        _=finish.cancelled()=>return Err("Stopped before recording".into()),
        s=sage_models::connect_dictation(key,voice)=>s.map_err(|e|e.to_string())?
    };
    let translate = !voice.translate_to.trim().is_empty();
    let (mut sink, mut stream) = session.ws.split();
    let mut gate = SpeechGate::default();
    let mut transcript = Transcript::default();
    let mut deadline = Instant::now() + Duration::from_secs(600);
    let mut finishing = false;
    let mut tail = 0;
    let mut next = Instant::now();
    let mut preview = String::new();
    status(
        app,
        state,
        "listening",
        "",
        if translate {
            "Translating"
        } else {
            "Listening"
        },
    );
    loop {
        let packet = tokio::select! {
            _=tokio::time::sleep_until(deadline)=>{
                if finishing{break}
                finish.cancel();continue;
            }
            _=finish.cancelled(),if !finishing=>{
                finishing=true;
                if !gate.heard(){return Err("No speech detected".into())}
                status(app,state,"processing",&preview,"Finishing…");
                tail=if translate{11}else{1};
                deadline=Instant::now()+Duration::from_millis(if translate{7100}else{2500});
                continue;
            }
            _=tokio::time::sleep_until(next), if tail>0=>{
                tail-=1;next=Instant::now()+Duration::from_millis(100);
                if tail==0{build_audio_stream_end_msg()}else{build_realtime_audio_msg(&STANDARD.encode([0u8;3200]),16000)}
            }
            chunk=rx.recv(),if !finishing=>{
                let data=chunk.ok_or("Microphone disconnected")?;
                gate.push(&STANDARD.decode(&data).map_err(|_|"Invalid microphone data")?);
                if gate.should_finish(voice.silence_ms){finish.cancel()}
                build_realtime_audio_msg(&data,16000)
            }
            frame=stream.next()=>{
                let msg=match frame{
                    Some(Ok(Message::Text(t)))=>t.as_bytes().to_vec(),
                    Some(Ok(Message::Binary(b)))=>b.to_vec(),
                    Some(Ok(Message::Ping(p)))=>{sink.send(Message::Pong(p)).await.map_err(|e|e.to_string())?;continue;}
                    Some(Ok(Message::Pong(_)))=>continue,
                    _ if finishing && tail==0=>break,
                    _=>return Err("Dictation disconnected. No text inserted.".into())
                };
                let v:serde_json::Value=serde_json::from_slice(&msg).map_err(|_|"Invalid dictation event")?;
                if v.get("goAway").is_some()||v.get("error").is_some(){return Err("Dictation session expired or rejected".into())}
                let content=&v["serverContent"];
                let updated=transcript.update(content,translate);
                if gate.heard() && updated!=preview{
                    preview=updated;
                    status(app,state,if finishing{"processing"}else{"listening"},&preview,if translate{"Translating"}else{"Dictating"});
                }
                if transcript.text().len()>64000{return Err("Dictation too long".into())}
                continue;
            }
        };
        timeout(
            Duration::from_secs(8),
            sink.send(Message::Text(packet.to_string().into())),
        )
        .await
        .map_err(|_| "Audio upload timed out")?
        .map_err(|e| e.to_string())?;
    }
    let text = transcript.text().trim();
    if text.is_empty() {
        Err("No final transcript received. Check your language and model.".into())
    } else {
        Ok(text.to_owned())
    }
}
