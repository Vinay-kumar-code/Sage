//! Resolve by accessible name in one foreground window. Never replay a mutation on timeout.
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[cfg(windows)]
mod native;
#[cfg(windows)]
pub use native::*;
#[cfg(not(windows))]
mod platform_stub {
    use super::*;
    pub fn foreground() -> isize {
        0
    }
    pub fn inspect(_: isize, _: bool) -> Result<(Scope, Vec<Control>), String> {
        Err("Windows UI Automation unavailable".into())
    }
    pub fn perform_scoped(_: &Scope, _: &Step, _: &dyn Fn() -> bool) -> Result<Effect, String> {
        Err("Windows UI Automation unavailable".into())
    }
    pub fn controls(_: isize, _: bool, _: &str) -> Result<Vec<Control>, String> {
        Err("Windows UI Automation unavailable".into())
    }
    pub fn perform(_: isize, _: bool, _: &Step, _: &dyn Fn() -> bool) -> Result<Effect, String> {
        Err("Windows UI Automation unavailable".into())
    }
    pub fn password_focused() -> Result<bool, String> {
        Ok(false)
    }
}
#[cfg(not(windows))]
pub use platform_stub::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Control {
    pub name: String,
    pub role: String,
    pub enabled: bool,
    pub bounds: [i32; 4], // physical desktop x, y, width, height
}

/// Never expose provider identity or a browser URL to the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    pub window: isize,
    pub document: Option<Vec<i32>>,
}

impl Scope {
    pub fn check(&self, current: &Self) -> Result<(), String> {
        if self != current {
            return Err(
                "Window or browser document changed. Inspect again before continuing.".into(),
            );
        }
        Ok(())
    }
}

pub const PAGE_SIZE: usize = 60;

/// Only presentation is paginated. Verification must consider every matching control.
pub fn page_of_controls(
    mut list: Vec<Control>,
    query: &str,
    role: &str,
    offset: usize,
) -> (Vec<Control>, usize) {
    let filter = query.trim().to_lowercase();
    list.retain(|c| {
        (role.trim().is_empty() || c.role.eq_ignore_ascii_case(role.trim()))
            && c.name.to_lowercase().contains(&filter)
    });
    list.sort_by_key(|c| {
        (
            c.name.trim().to_lowercase() != filter,
            matches!(c.role.as_str(), "text" | "other" | "document"),
            !c.enabled,
        )
    });
    let total = list.len();
    (
        list.into_iter().skip(offset).take(PAGE_SIZE).collect(),
        total,
    )
}

fn matches_name(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    a.eq_ignore_ascii_case(b) || (!a.is_ascii() && a.to_lowercase() == b.to_lowercase())
}

pub fn require_absent(controls: &[Control], name: &str) -> Result<(), String> {
    if controls.iter().any(|c| matches_name(&c.name, name)) {
        return Err("Expected result already visible. Reinspect before acting.".into());
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Activate,
    Fill,
    Wait,
    Guide,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub action: Operation,
    pub name: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub expect: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    #[serde(default)]
    pub page: bool,
    pub steps: Vec<Step>,
}

impl Plan {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=6).contains(&self.steps.len()) {
            return Err("Use one to six steps.".into());
        }
        for step in &self.steps {
            if step.name.trim().is_empty()
                || step.name.len() > 512
                || step.role.len() > 64
                || step
                    .expect
                    .as_ref()
                    .is_some_and(|v| v.trim().is_empty() || v.len() > 512)
            {
                return Err("Provide an exact accessible name for each target.".into());
            }
            if (step.action == Operation::Fill) != step.text.is_some()
                || step
                    .text
                    .as_ref()
                    .is_some_and(|t| t.is_empty() || t.len() > 4000 || t.contains('\0'))
            {
                return Err("Only fill accepts text (1–4000 bytes).".into());
            }
            if step.action == Operation::Activate && step.expect.is_none() && self.steps.len() > 1 {
                return Err(
                    "In a sequence, give each activation an expected new control name.".into(),
                );
            }
            if matches!(step.action, Operation::Guide | Operation::Wait) && step.expect.is_some() {
                return Err("Wait and guide take only name and role.".into());
            }
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    Verified,
    Dispatched,
    Guide(Control),
}

pub fn unique<'a>(
    items: &'a [Control],
    name: &str,
    role: &str,
) -> Result<Option<&'a Control>, String> {
    let mut matches = items.iter().filter(|c| {
        matches_name(&c.name, name)
            && (role.trim().is_empty() || c.role.eq_ignore_ascii_case(role.trim()))
    });
    let first = matches.next();
    if matches.next().is_some() {
        return Err("Ambiguous target. Specify the role or inspect again.".into());
    }
    Ok(first)
}

/// Only poll observations. A timeout after a write must never cause a duplicate write.
pub fn until<T>(
    limit: Duration,
    active: &dyn Fn() -> bool,
    mut probe: impl FnMut() -> Result<Option<T>, String>,
) -> Result<T, String> {
    let start = Instant::now();
    let mut delay = 20;
    loop {
        if !active() {
            return Err("Interrupted. Reinspect before continuing.".into());
        }
        let result = probe()?;
        if !active() {
            return Err("Interrupted. Reinspect before continuing.".into());
        }
        if let Some(value) = result {
            return Ok(value);
        }
        if start.elapsed() >= limit {
            return Err("Target not ready. Inspect the current window.".into());
        }
        std::thread::sleep(Duration::from_millis(delay).min(limit.saturating_sub(start.elapsed())));
        delay = (delay * 2).min(120);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_role_disambiguates_and_partial_is_not_a_match() {
        let mut items = vec![Control {
            name: "Save".into(),
            role: "button".into(),
            enabled: true,
            bounds: [1, 2, 3, 4],
        }];
        items.push(Control {
            role: "link".into(),
            ..items[0].clone()
        });
        assert!(unique(&items, "save", "").is_err());
        assert_eq!(unique(&items, "SAVE", "button").unwrap(), Some(&items[0]));
        assert_eq!(unique(&items, "Sav", "").unwrap(), None);
    }
    #[test]
    fn no_unchecked_chain_or_unknown_actions() {
        let p: Plan = serde_json::from_str(
            r#"{"steps":[{"name":"Save","action":"activate"},{"name":"Next","action":"wait"}]}"#,
        )
        .unwrap();
        assert!(p.validate().is_err());
        assert!(
            serde_json::from_str::<Plan>(r#"{"steps":[{"name":"Go","action":"run"}]}"#).is_err()
        );
        let p:Plan=serde_json::from_str(r#"{"page":true,"steps":[{"name":"Search","action":"fill","text":"test"},{"name":"Go","action":"activate","expect":"Results"}]}"#).unwrap();
        assert!(p.validate().is_ok());
    }
    #[test]
    fn browser_scope_cannot_cross_tabs_or_fall_back_to_chrome() {
        let page = Scope {
            window: 1,
            document: Some(vec![42, 1]),
        };
        assert!(page.check(&page).is_ok());
        assert!(page
            .check(&Scope {
                window: 1,
                document: Some(vec![42, 2])
            })
            .is_err());
        assert!(page
            .check(&Scope {
                window: 1,
                document: None
            })
            .is_err());
        assert!(page
            .check(&Scope {
                window: 2,
                document: page.document.clone()
            })
            .is_err());
    }
    #[test]
    fn paging_preserves_ambiguity_and_exact_results_beyond_sixty() {
        let mut rows = vec![
            Control {
                name: "Résumé link".into(),
                role: "link".into(),
                enabled: true,
                bounds: [0, 0, 1, 1]
            };
            70
        ];
        let mut button = rows[0].clone();
        button.role = "button".into();
        button.name = " Résumé ".into();
        rows.push(button.clone());
        let (first, count) = page_of_controls(rows.clone(), "résumé", "", 0);
        assert_eq!(count, 71);
        assert_eq!(first.len(), PAGE_SIZE);
        assert_eq!(first[0], button);
        assert_eq!(
            page_of_controls(rows.clone(), "", "", PAGE_SIZE).0.len(),
            11
        );
        assert_eq!(page_of_controls(rows.clone(), "", "BUTTON", 0).1, 1);
        assert!(require_absent(&rows, "RÉSUMÉ").is_err());
        rows.push(button);
        assert!(unique(&rows, "résumé", "").is_err());
    }
    #[test]
    fn recovers_on_second_observation_and_honors_stop() {
        let mut n = 0;
        assert_eq!(
            until(Duration::from_secs(1), &|| true, || {
                n += 1;
                Ok((n == 2).then_some(n))
            })
            .unwrap(),
            2
        );
        assert!(until::<()>(Duration::from_secs(1), &|| false, || panic!()).is_err());
    }
}
