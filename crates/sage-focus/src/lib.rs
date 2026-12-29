use chrono::{DateTime, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerKind {
    Countdown,
    Reminder,
    Stopwatch,
    Pomodoro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerState {
    Running,
    Paused,
    Completed,
    Stopped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerEntry {
    pub id: String,
    pub request_id: String,
    pub kind: TimerKind,
    pub label: String,
    pub state: TimerState,
    pub hidden: bool,
    pub total_secs: u64,
    pub remaining_secs: u64,
    pub elapsed_secs: u64,
    pub laps_secs: Vec<u64>,
    pub phase_label: Option<String>,
    pub focus_secs: u64,
    pub break_secs: u64,
    pub cycle: u32,
    pub max_cycles: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EyeCarePhase {
    Disabled,
    Counting,
    Preparing,
    Blackout,
    Restoring,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EyeCareState {
    pub enabled: bool,
    pub phase: EyeCarePhase,
    pub interval_secs: u64,
    pub break_secs: u64,
    pub warning_secs: u64,
    pub blank_screen: bool,
    pub strict_mode: bool,
    pub allow_media_pause: bool,
    pub active_elapsed_secs: u64,
    pub blackout_covered_secs: u64,
    pub coverage_verified: bool,
    pub paused: bool,
    pub locked_or_asleep: bool,
    pub pill_hidden: bool,
    pub completed_breaks: u64,
    pub interrupted_breaks: u64,
}

impl Default for EyeCareState {
    fn default() -> Self {
        Self {
            enabled: false,
            phase: EyeCarePhase::Disabled,
            interval_secs: 20 * 60,
            break_secs: 20,
            warning_secs: 15,
            blank_screen: true,
            strict_mode: true,
            allow_media_pause: true,
            active_elapsed_secs: 0,
            blackout_covered_secs: 0,
            coverage_verified: false,
            paused: false,
            locked_or_asleep: false,
            pill_hidden: false,
            completed_breaks: 0,
            interrupted_breaks: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerTickEvent {
    pub id: String,
    pub label: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusSnapshot {
    pub timers: Vec<TimerEntry>,
    pub eye_care: EyeCareState,
    #[serde(default)]
    pub pills_hidden: bool,
}

#[derive(Debug, Default)]
pub struct FocusScheduler {
    timers: BTreeMap<String, TimerEntry>,
    request_index: HashMap<String, (String, u64)>, // request_id -> (timer_id, duration_secs)
    pub eye_care: EyeCareState,
    pub pills_hidden: bool,
}

impl FocusScheduler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self) -> FocusSnapshot {
        FocusSnapshot {
            timers: self.timers.values().cloned().collect(),
            eye_care: self.eye_care.clone(),
            pills_hidden: self.pills_hidden,
        }
    }

    pub fn set_pills_hidden(&mut self, hidden: bool) {
        self.pills_hidden = hidden;
    }

    pub fn set_eye_care_pill_hidden(&mut self, hidden: bool) {
        self.eye_care.pill_hidden = hidden;
    }

    pub fn reset_eye_care(&mut self) -> Result<(), String> {
        if self.eye_care.phase == EyeCarePhase::Blackout {
            return Err(
                "20-20-20 break is active and cannot be reset until it completes.".to_string(),
            );
        }
        self.eye_care.paused = false;
        self.eye_care.active_elapsed_secs = 0;
        self.eye_care.blackout_covered_secs = 0;
        if self.eye_care.enabled {
            self.eye_care.phase = EyeCarePhase::Counting;
        }
        Ok(())
    }

    /// Infrastructure fallback when the OS fails to create blackout windows.
    /// Never expose to user gestures or model tools.
    pub fn abort_uncovered_blackout(&mut self) {
        if self.eye_care.phase == EyeCarePhase::Blackout {
            self.eye_care.phase = if self.eye_care.enabled {
                EyeCarePhase::Counting
            } else {
                EyeCarePhase::Disabled
            };
            self.eye_care.active_elapsed_secs = 0;
            self.eye_care.blackout_covered_secs = 0;
            self.eye_care.coverage_verified = false;
            self.eye_care.interrupted_breaks += 1;
        }
    }

    pub fn start_countdown(
        &mut self,
        request_id: &str,
        label: &str,
        duration_secs: u64,
        kind: TimerKind,
    ) -> Result<TimerEntry, String> {
        if duration_secs == 0 {
            return Err("Timer duration must be greater than zero.".to_string());
        }
        if let Some((existing_id, existing_dur)) = self.request_index.get(request_id) {
            if *existing_dur != duration_secs {
                return Err(format!(
                    "Conflicting duration for repeated request ID '{request_id}'."
                ));
            }
            if let Some(entry) = self.timers.get(existing_id) {
                return Ok(entry.clone());
            }
        }
        let id = sage_core::new_id("tmr");
        let now = Utc::now();
        let entry = TimerEntry {
            id: id.clone(),
            request_id: request_id.to_string(),
            kind,
            label: label.to_string(),
            state: TimerState::Running,
            hidden: false,
            total_secs: duration_secs,
            remaining_secs: duration_secs,
            elapsed_secs: 0,
            laps_secs: Vec::new(),
            phase_label: if kind == TimerKind::Reminder {
                Some("Reminder".to_string())
            } else {
                None
            },
            focus_secs: 0,
            break_secs: 0,
            cycle: 0,
            max_cycles: 0,
            created_at: now,
            updated_at: now,
        };
        self.request_index
            .insert(request_id.to_string(), (id.clone(), duration_secs));
        self.timers.insert(id, entry.clone());
        Ok(entry)
    }

    pub fn start_stopwatch(&mut self, request_id: &str, label: &str) -> TimerEntry {
        if let Some((existing_id, _)) = self.request_index.get(request_id) {
            if let Some(entry) = self.timers.get(existing_id) {
                return entry.clone();
            }
        }
        let id = sage_core::new_id("sw");
        let now = Utc::now();
        let entry = TimerEntry {
            id: id.clone(),
            request_id: request_id.to_string(),
            kind: TimerKind::Stopwatch,
            label: label.to_string(),
            state: TimerState::Running,
            hidden: false,
            total_secs: 0,
            remaining_secs: 0,
            elapsed_secs: 0,
            laps_secs: Vec::new(),
            phase_label: Some("Stopwatch".to_string()),
            focus_secs: 0,
            break_secs: 0,
            cycle: 0,
            max_cycles: 0,
            created_at: now,
            updated_at: now,
        };
        self.request_index.insert(request_id.to_string(), (id.clone(), 0));
        self.timers.insert(id, entry.clone());
        entry
    }

    pub fn start_pomodoro(
        &mut self,
        request_id: &str,
        focus_mins: u32,
        break_mins: u32,
        cycles: u32,
    ) -> Result<TimerEntry, String> {
        if focus_mins == 0 || break_mins == 0 {
            return Err("Focus and break durations must be greater than zero.".to_string());
        }
        let focus_secs = (focus_mins as u64) * 60;
        let break_secs = (break_mins as u64) * 60;
        if let Some((existing_id, _)) = self.request_index.get(request_id) {
            if let Some(entry) = self.timers.get(existing_id) {
                return Ok(entry.clone());
            }
        }
        let id = sage_core::new_id("pom");
        let now = Utc::now();
        let entry = TimerEntry {
            id: id.clone(),
            request_id: request_id.to_string(),
            kind: TimerKind::Pomodoro,
            label: format!("Pomodoro {focus_mins}/{break_mins}"),
            state: TimerState::Running,
            hidden: false,
            total_secs: focus_secs,
            remaining_secs: focus_secs,
            elapsed_secs: 0,
            laps_secs: Vec::new(),
            phase_label: Some("Focus".to_string()),
            focus_secs,
            break_secs,
            cycle: 1,
            max_cycles: cycles.max(1),
            created_at: now,
            updated_at: now,
        };
        self.request_index
            .insert(request_id.to_string(), (id.clone(), focus_secs));
        self.timers.insert(id, entry.clone());
        Ok(entry)
    }

    pub fn manage_timer(&mut self, id: &str, action: &str) -> Result<TimerEntry, String> {
        let entry = self
            .timers
            .get_mut(id)
            .ok_or_else(|| format!("Timer '{id}' not found. No timers were changed."))?;
        match action {
            "hide" => entry.hidden = true,
            "show" => entry.hidden = false,
            "pause" => {
                if entry.state == TimerState::Running {
                    entry.state = TimerState::Paused;
                }
            }
            "resume" => {
                if entry.state == TimerState::Paused {
                    entry.state = TimerState::Running;
                }
            }
            "reset" => {
                entry.remaining_secs = entry.total_secs;
                entry.elapsed_secs = 0;
                entry.laps_secs.clear();
                if entry.kind == TimerKind::Pomodoro {
                    entry.cycle = 1;
                    entry.phase_label = Some("Focus".to_string());
                    entry.total_secs = entry.focus_secs;
                    entry.remaining_secs = entry.focus_secs;
                }
                entry.state = TimerState::Paused;
            }
            "lap" => {
                if entry.kind == TimerKind::Stopwatch {
                    entry.laps_secs.push(entry.elapsed_secs);
                }
            }
            "skip_phase" => {
                if entry.kind == TimerKind::Pomodoro {
                    advance_pomodoro_phase(entry);
                }
            }
            "add_minute" => {
                if entry.kind != TimerKind::Stopwatch {
                    entry.total_secs = entry.total_secs.saturating_add(60);
                    entry.remaining_secs = entry.remaining_secs.saturating_add(60);
                    if entry.state == TimerState::Completed {
                        entry.state = TimerState::Running;
                    }
                }
            }
            "stop" => {
                entry.state = TimerState::Stopped;
            }
            other => return Err(format!("Unknown timer action: {other}")),
        }
        entry.updated_at = Utc::now();
        Ok(entry.clone())
    }

    pub fn pause_all_timers(&mut self) -> usize {
        let mut count = 0;
        let now = Utc::now();
        for entry in self.timers.values_mut() {
            if entry.state == TimerState::Running {
                entry.state = TimerState::Paused;
                entry.updated_at = now;
                count += 1;
            }
        }
        count
    }

    pub fn resume_all_timers(&mut self) -> usize {
        let mut count = 0;
        let now = Utc::now();
        for entry in self.timers.values_mut() {
            if entry.state == TimerState::Paused {
                entry.state = TimerState::Running;
                entry.updated_at = now;
                count += 1;
            }
        }
        count
    }

    pub fn remove_timer(&mut self, id: &str) -> bool {
        let Some(timer) = self.timers.remove(id) else {
            return false;
        };
        self.request_index.remove(&timer.request_id);
        true
    }

    pub fn find_latest_active_id(&self, kind: Option<TimerKind>) -> Option<String> {
        self.timers
            .values()
            .filter(|t| matches!(t.state, TimerState::Running | TimerState::Paused))
            .filter(|t| kind.map(|k| t.kind == k).unwrap_or(true))
            .max_by_key(|t| t.updated_at)
            .map(|t| t.id.clone())
    }

    /// Stops all ordinary timers. Strict 20-20-20 eye care is explicitly excluded.
    pub fn stop_all_timers(&mut self) -> usize {
        let mut count = 0;
        let now = Utc::now();
        for entry in self.timers.values_mut() {
            if matches!(entry.state, TimerState::Running | TimerState::Paused) {
                entry.state = TimerState::Stopped;
                entry.updated_at = now;
                count += 1;
            }
        }
        count
    }

    /// Only a direct user gesture can dismiss a rest when strict mode is off.
    /// Never expose this to model tools.
    pub fn control_eye_care(&mut self, action: &str) -> Result<(), String> {
        if !self.eye_care.enabled {
            return Err("Start eye care first.".into());
        }
        match action {
            "skip"
                if matches!(
                    self.eye_care.phase,
                    EyeCarePhase::Blackout | EyeCarePhase::Preparing
                ) =>
            {
                if self.eye_care.strict_mode {
                    return Err(
                        "Strict 20-20-20 mode is active. Wait for the full break to finish."
                            .into(),
                    );
                }
                self.eye_care.phase = EyeCarePhase::Counting;
                self.eye_care.coverage_verified = false;
                self.eye_care.interrupted_breaks += 1;
                self.reset_eye_care()?;
            }
            _ if self.eye_care.phase == EyeCarePhase::Blackout => {
                return Err("Rest in progress.".into())
            }
            "pause" => self.eye_care.paused = true,
            "resume" => self.eye_care.paused = false,
            "reset" => self.reset_eye_care()?,
            "skip" => self.eye_care.active_elapsed_secs = self.eye_care.interval_secs,
            _ => return Err("Unknown eye care control.".into()),
        }
        Ok(())
    }

    pub fn set_eye_care_enabled(&mut self, enabled: bool) -> Result<(), String> {
        if !enabled && self.eye_care.phase == EyeCarePhase::Blackout {
            let msg = if self.eye_care.strict_mode {
                "Strict 20-20-20 blackout is active. Wait for the full break to finish."
            } else {
                "20-20-20 blackout is active. Press Esc to skip before disabling eye care."
            };
            return Err(msg.to_string());
        }
        if !enabled {
            self.eye_care.paused = false;
        }
        self.eye_care.enabled = enabled;
        if enabled {
            if self.eye_care.phase == EyeCarePhase::Disabled {
                self.eye_care.phase = EyeCarePhase::Counting;
                self.eye_care.active_elapsed_secs = 0;
                self.eye_care.blackout_covered_secs = 0;
                self.eye_care.coverage_verified = false;
            }
        } else {
            self.eye_care.phase = EyeCarePhase::Disabled;
            self.eye_care.active_elapsed_secs = 0;
            self.eye_care.blackout_covered_secs = 0;
            self.eye_care.coverage_verified = false;
        }
        Ok(())
    }

    pub fn set_eye_care_coverage(&mut self, verified: bool) {
        if self.eye_care.phase == EyeCarePhase::Blackout && !verified && self.eye_care.coverage_verified {
            // Coverage interrupted: restart fresh continuous 20 seconds once restored.
            self.eye_care.blackout_covered_secs = 0;
            self.eye_care.interrupted_breaks += 1;
        }
        self.eye_care.coverage_verified = verified;
    }

    pub fn set_desktop_locked_or_asleep(&mut self, locked: bool) {
        if locked && !self.eye_care.locked_or_asleep && self.eye_care.phase == EyeCarePhase::Blackout {
            // Suspend blackout overlays during lock/sleep; keep pending break to restore on return.
            self.eye_care.blackout_covered_secs = 0;
            self.eye_care.coverage_verified = false;
            self.eye_care.interrupted_breaks += 1;
        }
        self.eye_care.locked_or_asleep = locked;
    }

    /// Advances monotonic time by `delta_secs` and returns consolidated notifications.
    pub fn tick(&mut self, delta_secs: u64) -> Vec<TimerTickEvent> {
        let mut events = Vec::new();
        let now = Utc::now();

        for entry in self.timers.values_mut() {
            if entry.state != TimerState::Running {
                continue;
            }
            match entry.kind {
                TimerKind::Stopwatch => {
                    entry.elapsed_secs = entry.elapsed_secs.saturating_add(delta_secs);
                    entry.updated_at = now;
                }
                TimerKind::Countdown | TimerKind::Reminder => {
                    if delta_secs >= entry.remaining_secs {
                        entry.remaining_secs = 0;
                        entry.state = TimerState::Completed;
                        entry.updated_at = now;
                        events.push(TimerTickEvent {
                            id: entry.id.clone(),
                            label: entry.label.clone(),
                            message: if entry.kind == TimerKind::Reminder {
                                format!("Reminder: {}", entry.label)
                            } else {
                                format!("{} finished.", entry.label)
                            },
                        });
                    } else {
                        entry.remaining_secs -= delta_secs;
                        entry.updated_at = now;
                    }
                }
                TimerKind::Pomodoro => {
                    let mut rem_delta = delta_secs;
                    let mut transitions = 0u32;
                    while rem_delta > 0 && entry.state == TimerState::Running {
                        if rem_delta >= entry.remaining_secs {
                            rem_delta -= entry.remaining_secs;
                            advance_pomodoro_phase(entry);
                            transitions += 1;
                        } else {
                            entry.remaining_secs -= rem_delta;
                            rem_delta = 0;
                        }
                    }
                    entry.updated_at = now;
                    if transitions == 1 {
                        let phase = entry.phase_label.clone().unwrap_or_else(|| "Done".into());
                        events.push(TimerTickEvent {
                            id: entry.id.clone(),
                            label: entry.label.clone(),
                            message: format!("{} moved to {}.", entry.label, phase),
                        });
                    } else if transitions > 1 {
                        let phase = entry.phase_label.clone().unwrap_or_else(|| "Done".into());
                        events.push(TimerTickEvent {
                            id: entry.id.clone(),
                            label: entry.label.clone(),
                            message: format!(
                                "{} completed {transitions} phases while away. Current phase: {phase}.",
                                entry.label
                            ),
                        });
                    }
                }
            }
        }

        // Strict 20-20-20 eye-care state machine (monotonic, ignores quiet hours & stop-all).
        if self.eye_care.enabled && !self.eye_care.paused && !self.eye_care.locked_or_asleep {
            match self.eye_care.phase {
                EyeCarePhase::Disabled => {
                    self.eye_care.phase = EyeCarePhase::Counting;
                }
                EyeCarePhase::Counting => {
                    self.eye_care.active_elapsed_secs =
                        self.eye_care.active_elapsed_secs.saturating_add(delta_secs);
                    let warn_at = self
                        .eye_care
                        .interval_secs
                        .saturating_sub(self.eye_care.warning_secs);
                    if self.eye_care.active_elapsed_secs >= self.eye_care.interval_secs {
                        self.eye_care.phase = EyeCarePhase::Blackout;
                        self.eye_care.blackout_covered_secs = 0;
                    } else if self.eye_care.warning_secs > 0
                        && self.eye_care.active_elapsed_secs >= warn_at
                    {
                        self.eye_care.phase = EyeCarePhase::Preparing;
                        events.push(TimerTickEvent {
                            id: "eye-care".into(),
                            label: "Strict 20-20-20".into(),
                            message: "Eye break soon: look approximately 20 feet away.".into(),
                        });
                    }
                }
                EyeCarePhase::Preparing => {
                    self.eye_care.active_elapsed_secs =
                        self.eye_care.active_elapsed_secs.saturating_add(delta_secs);
                    if self.eye_care.active_elapsed_secs >= self.eye_care.interval_secs {
                        self.eye_care.phase = EyeCarePhase::Blackout;
                        self.eye_care.blackout_covered_secs = 0;
                    }
                }
                EyeCarePhase::Blackout => {
                    if self.eye_care.coverage_verified {
                        self.eye_care.blackout_covered_secs =
                            self.eye_care.blackout_covered_secs.saturating_add(delta_secs);
                        if self.eye_care.blackout_covered_secs >= self.eye_care.break_secs {
                            self.eye_care.phase = EyeCarePhase::Restoring;
                            self.eye_care.completed_breaks += 1;
                            self.eye_care.active_elapsed_secs = 0;
                            self.eye_care.blackout_covered_secs = 0;
                            self.eye_care.coverage_verified = false;
                            // Immediately ready to count the next active interval.
                            self.eye_care.phase = EyeCarePhase::Counting;
                        }
                    }
                }
                EyeCarePhase::Restoring => {
                    self.eye_care.phase = EyeCarePhase::Counting;
                }
            }
        }

        events
    }
}

fn advance_pomodoro_phase(entry: &mut TimerEntry) {
    let is_focus = entry.phase_label.as_deref() == Some("Focus");
    if is_focus {
        entry.phase_label = Some("Break".to_string());
        entry.total_secs = entry.break_secs;
        entry.remaining_secs = entry.break_secs;
    } else if entry.cycle >= entry.max_cycles {
        entry.state = TimerState::Completed;
        entry.phase_label = Some("Completed".to_string());
        entry.remaining_secs = 0;
    } else {
        entry.cycle += 1;
        entry.phase_label = Some("Focus".to_string());
        entry.total_secs = entry.focus_secs;
        entry.remaining_secs = entry.focus_secs;
    }
}

pub fn in_quiet_hours(now_local: NaiveTime, start_hhmm: &str, end_hhmm: &str) -> bool {
    let Ok(start) = NaiveTime::parse_from_str(start_hhmm, "%H:%M") else {
        return false;
    };
    let Ok(end) = NaiveTime::parse_from_str(end_hhmm, "%H:%M") else {
        return false;
    };
    if start <= end {
        now_local >= start && now_local < end
    } else {
        now_local >= start || now_local < end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_idempotency_and_zero_rejection() {
        let mut sched = FocusScheduler::new();
        assert!(sched.start_countdown("r0", "Bad", 0, TimerKind::Countdown).is_err());
        let t1 = sched.start_countdown("r1", "Focus", 1500, TimerKind::Countdown).unwrap();
        let t2 = sched.start_countdown("r1", "Focus", 1500, TimerKind::Countdown).unwrap();
        assert_eq!(t1.id, t2.id);
        assert!(sched.start_countdown("r1", "Focus", 600, TimerKind::Countdown).is_err());
        assert!(sched.remove_timer(&t1.id));
        assert!(sched.start_countdown("r1", "Focus", 600, TimerKind::Countdown).is_ok());
    }

    #[test]
    fn stopwatch_pause_resume_reset() {
        let mut sched = FocusScheduler::new();
        let sw = sched.start_stopwatch("sw1", "Stopwatch");
        sched.tick(10);
        sched.manage_timer(&sw.id, "pause").unwrap();
        sched.tick(5);
        sched.manage_timer(&sw.id, "resume").unwrap();
        sched.tick(2);
        assert_eq!(sched.snapshot().timers[0].elapsed_secs, 12);
        sched.manage_timer(&sw.id, "reset").unwrap();
        assert_eq!(sched.snapshot().timers[0].elapsed_secs, 0);
    }

    #[test]
    fn pomodoro_consolidates_missed_transitions() {
        let mut sched = FocusScheduler::new();
        sched.start_pomodoro("p1", 25, 5, 4).unwrap();
        let events = sched.tick(32 * 60);
        assert_eq!(events.len(), 1);
        assert!(events[0].message.contains("2 phases"));
    }

    #[test]
    fn strict_eye_care_cannot_be_stopped_by_stop_all_and_needs_full_coverage() {
        let mut sched = FocusScheduler::new();
        sched.start_countdown("t1", "Work", 1800, TimerKind::Countdown).unwrap();
        sched.set_eye_care_enabled(true).unwrap();
        sched.tick(20 * 60);
        assert_eq!(sched.eye_care.phase, EyeCarePhase::Blackout);
        assert_eq!(sched.stop_all_timers(), 1);
        assert_eq!(sched.eye_care.phase, EyeCarePhase::Blackout);
        assert!(sched.set_eye_care_enabled(false).is_err());
        // Without verified coverage, timer does not progress.
        sched.tick(20);
        assert_eq!(sched.eye_care.phase, EyeCarePhase::Blackout);
        // Verify coverage and interrupt at 10s -> resets to 0.
        sched.set_eye_care_coverage(true);
        sched.tick(10);
        assert_eq!(sched.eye_care.blackout_covered_secs, 10);
        sched.set_eye_care_coverage(false);
        assert_eq!(sched.eye_care.blackout_covered_secs, 0);
        assert_eq!(sched.eye_care.interrupted_breaks, 1);
        // Fresh 20 uninterrupted seconds completes break.
        sched.set_eye_care_coverage(true);
        sched.tick(20);
        assert_eq!(sched.eye_care.phase, EyeCarePhase::Counting);
        assert_eq!(sched.eye_care.completed_breaks, 1);
    }
}

#[test]
fn eye_controls_keep_time_and_distinguish_skip_from_completion() {
    let mut f = FocusScheduler::new();
    f.set_eye_care_enabled(true).unwrap();
    f.tick(23);
    f.control_eye_care("pause").unwrap();
    f.tick(57);
    assert_eq!(f.eye_care.active_elapsed_secs, 23);
    f.control_eye_care("resume").unwrap();
    f.tick(1177);
    assert_eq!(f.eye_care.phase, EyeCarePhase::Blackout);
    assert!(f.reset_eye_care().is_err());
    // Default strict mode locks out skipping during the break.
    assert!(f.control_eye_care("skip").is_err());
    assert_eq!(f.eye_care.phase, EyeCarePhase::Blackout);
    // Turning off strict mode permits skipping, recording an interrupted break.
    f.eye_care.strict_mode = false;
    f.control_eye_care("skip").unwrap();
    assert_eq!(f.eye_care.completed_breaks, 0);
    assert_eq!(f.eye_care.interrupted_breaks, 1);
    assert_eq!(f.eye_care.active_elapsed_secs, 0);
}

#[test]
fn strict_mode_blocks_preparing_skip_and_abort_recovers_failed_overlay() {
    let mut f = FocusScheduler::new();
    f.set_eye_care_enabled(true).unwrap();
    f.tick(1190);
    assert_eq!(f.eye_care.phase, EyeCarePhase::Preparing);
    assert!(f.control_eye_care("skip").is_err());
    f.tick(10);
    assert_eq!(f.eye_care.phase, EyeCarePhase::Blackout);
    assert!(f.control_eye_care("skip").is_err());
    assert!(f.set_eye_care_enabled(false).is_err());
    f.abort_uncovered_blackout();
    assert_eq!(f.eye_care.phase, EyeCarePhase::Counting);
    assert_eq!(f.eye_care.interrupted_breaks, 1);
}
