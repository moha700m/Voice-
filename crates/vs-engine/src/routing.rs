//! Routing validation: detects audio feedback loops and risky configurations before streams start.

use crate::devices::{cable_family, classify_virtual};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Starting would create a loop or otherwise break audio; the engine refuses.
    Error,
    /// Works, but the user should know (e.g. monitoring through speakers).
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutingIssue {
    pub severity: Severity,
    /// Stable machine-readable code, translated in the UI.
    pub code: &'static str,
    pub detail: String,
}

/// Names (and form factors) of the devices a configuration would use.
#[derive(Debug, Clone, Default)]
pub struct RoutingPlan<'a> {
    pub input_name: Option<&'a str>,
    pub virtual_output_name: Option<&'a str>,
    pub monitor_name: Option<&'a str>,
    pub monitor_type: Option<&'a str>,
    pub monitor_enabled: bool,
}

pub fn validate(plan: &RoutingPlan) -> Vec<RoutingIssue> {
    let mut issues = Vec::new();
    let mut push = |severity, code, detail: String| {
        issues.push(RoutingIssue {
            severity,
            code,
            detail,
        })
    };

    if let (Some(input), Some(out)) = (plan.input_name, plan.virtual_output_name) {
        let (fi, fo) = (cable_family(input), cable_family(out));
        if fi.is_some() && fi == fo {
            push(
                Severity::Error,
                "loop_input_is_virtual_output",
                format!("'{input}' records what Voice Studio plays into '{out}' — that is a feedback loop."),
            );
        }
    }
    if let (Some(m), Some(v)) = (plan.monitor_name, plan.virtual_output_name) {
        if plan.monitor_enabled && m == v {
            push(
                Severity::Error,
                "monitor_equals_virtual_output",
                format!("Monitoring and the virtual microphone both use '{m}'."),
            );
        }
    }
    if let Some(input) = plan.input_name {
        if classify_virtual(input).is_some() && plan.virtual_output_name.is_none() {
            push(
                Severity::Warning,
                "input_is_virtual",
                format!("The selected microphone '{input}' is a virtual device, not a physical microphone."),
            );
        }
    }
    match plan.virtual_output_name {
        None => push(
            Severity::Info,
            "no_virtual_output",
            "No virtual microphone selected: only you (monitoring) will hear the processed voice.".into(),
        ),
        Some(v) if classify_virtual(v).is_none() => push(
            Severity::Warning,
            "virtual_output_not_a_cable",
            format!("'{v}' is not a recognised virtual cable; the processed voice will play out loud there."),
        ),
        _ => {}
    }
    if plan.monitor_enabled {
        let speakerish = plan.monitor_type == Some("speaker")
            || plan
                .monitor_name
                .map(|n| {
                    let n = n.to_lowercase();
                    n.contains("speaker") || n.contains("مكبر")
                })
                .unwrap_or(false);
        if speakerish {
            push(
                Severity::Warning,
                "monitor_on_speakers",
                "Monitoring through speakers can cause echo or howling feedback. Use headphones."
                    .into(),
            );
        }
    }
    issues
}

pub fn has_errors(issues: &[RoutingIssue]) -> bool {
    issues.iter().any(|i| i.severity == Severity::Error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_cable_loop() {
        let plan = RoutingPlan {
            input_name: Some("CABLE Output (VB-Audio Virtual Cable)"),
            virtual_output_name: Some("CABLE Input (VB-Audio Virtual Cable)"),
            ..Default::default()
        };
        let issues = validate(&plan);
        assert!(has_errors(&issues));
        assert!(issues
            .iter()
            .any(|i| i.code == "loop_input_is_virtual_output"));
    }

    #[test]
    fn different_cables_are_not_a_loop() {
        let plan = RoutingPlan {
            input_name: Some("CABLE-A Output (VB-Audio Cable A)"),
            virtual_output_name: Some("CABLE Input (VB-Audio Virtual Cable)"),
            ..Default::default()
        };
        assert!(!has_errors(&validate(&plan)));
    }

    #[test]
    fn normal_setup_is_clean() {
        let plan = RoutingPlan {
            input_name: Some("Microphone (USB Mic)"),
            virtual_output_name: Some("CABLE Input (VB-Audio Virtual Cable)"),
            monitor_name: Some("Headphones (USB Headset)"),
            monitor_type: Some("headphones"),
            monitor_enabled: true,
        };
        assert!(validate(&plan).is_empty());
    }

    #[test]
    fn warns_about_speakers_and_non_cable_outputs() {
        let plan = RoutingPlan {
            input_name: Some("Microphone (USB Mic)"),
            virtual_output_name: Some("Speakers (Realtek(R) Audio)"),
            monitor_name: Some("Speakers (Realtek(R) Audio)"),
            monitor_type: Some("speaker"),
            monitor_enabled: true,
        };
        let issues = validate(&plan);
        let codes: Vec<_> = issues.iter().map(|i| i.code).collect();
        assert!(codes.contains(&"virtual_output_not_a_cable"));
        assert!(codes.contains(&"monitor_on_speakers"));
        assert!(codes.contains(&"monitor_equals_virtual_output"));
    }

    #[test]
    fn works_without_virtual_cable() {
        // Microphone testing must remain possible without VB-CABLE installed.
        let plan = RoutingPlan {
            input_name: Some("Microphone (USB Mic)"),
            monitor_name: Some("Headphones"),
            monitor_type: Some("headphones"),
            monitor_enabled: true,
            ..Default::default()
        };
        let issues = validate(&plan);
        assert!(!has_errors(&issues));
        assert!(issues.iter().any(|i| i.code == "no_virtual_output"));
    }
}
