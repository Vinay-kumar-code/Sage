use chrono::Utc;
use sage_store::HermesRunRecord;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum HermesError {
    #[error("Blocked by Local only mode.")]
    LocalOnlyBlocked,
    #[error("Hermes server URL is not configured.")]
    MissingUrl,
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Server returned {status}: {body}")]
    Remote { status: u16, body: String },
    #[error("Invalid operation: {0}")]
    Invalid(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HermesCapabilities {
    pub connected: bool,
    pub endpoint: String,
    pub supports_runs: bool,
    pub supports_events_sse: bool,
    pub supports_idempotency: bool,
    pub supports_steer: bool,
    pub supports_approvals: bool,
    pub supports_cancel: bool,
    pub raw: serde_json::Value,
    pub missing_notes: Vec<String>,
}

pub struct HermesClient {
    http: reqwest::Client,
    pub base_url: String,
    pub api_key: Option<String>,
    pub profile: String,
}

impl HermesClient {
    pub fn new(base_url: &str, api_key: Option<String>, profile: &str) -> Result<Self, HermesError> {
        let trimmed = base_url.trim().trim_end_matches('/').to_string();
        if trimmed.is_empty() {
            return Err(HermesError::MissingUrl);
        }
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self {
            http,
            base_url: trimmed,
            api_key,
            profile: if profile.trim().is_empty() {
                "default".to_string()
            } else {
                profile.trim().to_string()
            },
        })
    }

    fn auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let req = req.header("X-Hermes-Profile", &self.profile);
        if let Some(key) = &self.api_key {
            if !key.trim().is_empty() {
                return req.bearer_auth(key.trim());
            }
        }
        req
    }

    pub async fn get_capabilities(&self, local_only: bool) -> Result<HermesCapabilities, HermesError> {
        if local_only {
            return Err(HermesError::LocalOnlyBlocked);
        }
        let url = format!("{}/v1/capabilities", self.base_url);
        let resp = self.auth(self.http.get(&url)).send().await?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            return Err(HermesError::Remote {
                status: status.as_u16(),
                body: text,
            });
        }
        let raw: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
        let supports = |key: &str| raw.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
        let supports_runs = supports("runs") || raw.get("endpoints").and_then(|e| e.get("/v1/runs")).is_some() || raw.is_object();
        let supports_events_sse = supports("events_sse") || supports("streaming");
        let supports_idempotency = supports("idempotency");
        let supports_steer = supports("steer");
        let supports_approvals = supports("approvals");
        let supports_cancel = supports("cancel") || supports("stop");

        let mut missing_notes = Vec::new();
        if !supports_idempotency {
            missing_notes.push("Server did not declare idempotency support; timed-out submissions will be marked unknown and reconciled before retry.".into());
        }
        if !supports_events_sse {
            missing_notes.push("Event stream not declared; polling GET /v1/runs/{id} will be used.".into());
        }
        if !supports_steer {
            missing_notes.push("Steering is not advertised for this profile.".into());
        }

        Ok(HermesCapabilities {
            connected: true,
            endpoint: self.base_url.clone(),
            supports_runs,
            supports_events_sse,
            supports_idempotency,
            supports_steer,
            supports_approvals,
            supports_cancel,
            raw,
            missing_notes,
        })
    }

    pub fn prepare_record(&self, instruction: &str, session_id: Option<&str>) -> HermesRunRecord {
        let now = Utc::now();
        let local_id = format!("hreq_{}", Uuid::new_v4().simple());
        HermesRunRecord {
            local_request_id: local_id.clone(),
            idempotency_key: format!("sage-{local_id}"),
            remote_run_id: None,
            profile: self.profile.clone(),
            session_id: session_id
                .filter(|s| !s.trim().is_empty())
                .map(String::from)
                .unwrap_or_else(|| format!("hsess_{}", Uuid::new_v4().simple())),
            instruction: instruction.to_string(),
            status: "pending_submit".to_string(),
            last_event_seq: 0,
            output_text: String::new(),
            error_text: None,
            artifacts: Vec::new(),
            created_at: now,
            updated_at: now,
        }
    }

    /// Submits a persisted `HermesRunRecord` to `POST /v1/runs`.
    /// On network timeout, returns an updated record with `status = "unknown"` so callers
    /// reconcile before creating duplicate remote work.
    pub async fn submit_run(
        &self,
        mut record: HermesRunRecord,
        local_only: bool,
    ) -> Result<HermesRunRecord, HermesError> {
        if local_only {
            return Err(HermesError::LocalOnlyBlocked);
        }
        let url = format!("{}/v1/runs", self.base_url);
        let body = json!({
            "instruction": record.instruction,
            "session_id": record.session_id,
            "profile": record.profile,
            "idempotency_key": record.idempotency_key,
        });
        let req = self
            .auth(self.http.post(&url))
            .header("Idempotency-Key", &record.idempotency_key)
            .json(&body);

        match req.send().await {
            Ok(resp) => {
                let status = resp.status();
                let text = resp.text().await.unwrap_or_default();
                if !status.is_success() {
                    record.status = "failed".to_string();
                    record.error_text = Some(format!("HTTP {status}: {text}"));
                    record.updated_at = Utc::now();
                    return Ok(record);
                }
                let val: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
                record.remote_run_id = val["id"].as_str().or_else(|| val["run_id"].as_str()).map(String::from);
                record.status = val["status"].as_str().unwrap_or("queued").to_string();
                record.updated_at = Utc::now();
                Ok(record)
            }
            Err(err) => {
                record.status = "unknown".to_string();
                record.error_text = Some(format!(
                    "Submission outcome unknown ({err}). Reconcile before submitting again."
                ));
                record.updated_at = Utc::now();
                Ok(record)
            }
        }
    }

    pub async fn poll_run(
        &self,
        mut record: HermesRunRecord,
        local_only: bool,
    ) -> Result<HermesRunRecord, HermesError> {
        if local_only {
            return Err(HermesError::LocalOnlyBlocked);
        }
        let Some(run_id) = record.remote_run_id.clone() else {
            return Err(HermesError::Invalid("Run has no remote ID yet.".into()));
        };
        let url = format!("{}/v1/runs/{run_id}", self.base_url);
        let resp = self.auth(self.http.get(&url)).send().await?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            return Err(HermesError::Remote {
                status: status.as_u16(),
                body: text,
            });
        }
        let val: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
        if let Some(st) = val["status"].as_str() {
            record.status = st.to_string();
        }
        if let Some(out) = val["output"].as_str() {
            record.output_text = out.to_string();
        }
        if let Some(seq) = val["last_event_seq"].as_u64() {
            if seq > record.last_event_seq {
                record.last_event_seq = seq;
            }
        }
        if let Some(arr) = val["artifacts"].as_array() {
            record.artifacts = arr.iter().filter_map(|a| a.as_str().map(String::from)).collect();
        }
        record.updated_at = Utc::now();
        Ok(record)
    }

    pub async fn steer_run(
        &self,
        record: &HermesRunRecord,
        instruction: &str,
        local_only: bool,
    ) -> Result<(), HermesError> {
        if local_only {
            return Err(HermesError::LocalOnlyBlocked);
        }
        if matches!(record.status.as_str(), "completed" | "failed" | "cancelled") {
            return Err(HermesError::Invalid(format!(
                "Cannot steer a run in terminal state '{}'.",
                record.status
            )));
        }
        let Some(run_id) = &record.remote_run_id else {
            return Err(HermesError::Invalid("Run has no remote ID.".into()));
        };
        let url = format!("{}/v1/runs/{run_id}/steer", self.base_url);
        let resp = self
            .auth(self.http.post(&url))
            .json(&json!({ "instruction": instruction }))
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(HermesError::Remote {
                status: resp.status().as_u16(),
                body: resp.text().await.unwrap_or_default(),
            });
        }
        Ok(())
    }

    pub async fn stop_run(
        &self,
        mut record: HermesRunRecord,
        local_only: bool,
    ) -> Result<HermesRunRecord, HermesError> {
        if local_only {
            return Err(HermesError::LocalOnlyBlocked);
        }
        let Some(run_id) = record.remote_run_id.clone() else {
            return Err(HermesError::Invalid("Run has no remote ID.".into()));
        };
        let url = format!("{}/v1/runs/{run_id}/cancel", self.base_url);
        record.status = "stop_requested".to_string();
        record.updated_at = Utc::now();
        match self.auth(self.http.post(&url)).send().await {
            Ok(resp) if resp.status().is_success() => {
                let text = resp.text().await.unwrap_or_default();
                let val: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
                if let Some(st) = val["status"].as_str() {
                    record.status = st.to_string();
                }
                Ok(record)
            }
            Ok(resp) => {
                record.error_text = Some(format!("Stop request returned HTTP {}", resp.status()));
                Ok(record)
            }
            Err(e) => {
                record.error_text = Some(format!("Stop acknowledgement timed out: {e}. Refresh to reconcile."));
                Ok(record)
            }
        }
    }

    pub async fn respond_approval(
        &self,
        run_id: &str,
        approval_id: &str,
        decision: &str,
        local_only: bool,
    ) -> Result<(), HermesError> {
        if local_only {
            return Err(HermesError::LocalOnlyBlocked);
        }
        let url = format!("{}/v1/runs/{run_id}/approvals/{approval_id}", self.base_url);
        let resp = self
            .auth(self.http.post(&url))
            .json(&json!({ "decision": decision }))
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(HermesError::Remote {
                status: resp.status().as_u16(),
                body: resp.text().await.unwrap_or_default(),
            });
        }
        Ok(())
    }
}

/// Filters duplicate SSE/polling events based on strictly increasing sequence numbers.
pub fn should_accept_event(current_seq: u64, incoming_seq: u64) -> bool {
    incoming_seq > current_seq
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedup_ignores_duplicate_or_older_events() {
        assert!(!should_accept_event(5, 5));
        assert!(!should_accept_event(5, 3));
        assert!(should_accept_event(5, 6));
    }

    #[test]
    fn prepare_record_generates_stable_idempotency_key() {
        let client = HermesClient::new("http://127.0.0.1:8080", None, "default").unwrap();
        let rec = client.prepare_record("Audit repo", None);
        assert!(rec.idempotency_key.starts_with("sage-hreq_"));
        assert_eq!(rec.status, "pending_submit");
    }
}
