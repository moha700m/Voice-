//! Audio device enumeration and virtual-cable (VB-CABLE etc.) detection.

use cpal::traits::{DeviceTrait, HostTrait};
use cpal::{DeviceType, SampleFormat};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// What kind of virtual audio device a name refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VirtualKind {
    /// VB-Audio VB-CABLE (including A/B/C/D and Hi-Fi variants).
    VbCable,
    /// VB-Audio VoiceMeeter virtual inputs/outputs.
    VoiceMeeter,
    /// Other recognised virtual cables (e.g. "Virtual Audio Cable" lines).
    Other,
}

/// Recognise virtual cable endpoints by their Windows friendly names, e.g.
/// `CABLE Input (VB-Audio Virtual Cable)` (playback side) and
/// `CABLE Output (VB-Audio Virtual Cable)` (recording side).
pub fn classify_virtual(name: &str) -> Option<VirtualKind> {
    let n = name.to_lowercase();
    if n.contains("voicemeeter") {
        return Some(VirtualKind::VoiceMeeter);
    }
    if n.contains("vb-audio") || n.contains("vb-cable") {
        return Some(VirtualKind::VbCable);
    }
    // Renamed endpoints still start with "CABLE Input"/"CABLE-A Output"/"CABLE In 16ch".
    let head = n.split('(').next().unwrap_or("").trim();
    if head.starts_with("cable")
        && [" input", " output", " in ", " out "]
            .iter()
            .any(|w| format!("{head} ").contains(w))
    {
        return Some(VirtualKind::VbCable);
    }
    if n.contains("virtual audio cable") || n.contains("virtual cable") {
        return Some(VirtualKind::Other);
    }
    None
}

/// Identifier of a cable pair, used to detect loops (input side and output side share it).
/// For `CABLE-A Input (VB-Audio Cable A)` → `cable-a`; plain VB-CABLE → `cable`.
pub fn cable_family(name: &str) -> Option<String> {
    classify_virtual(name)?;
    let n = name.to_lowercase();
    let head = n.split('(').next().unwrap_or(&n).trim().to_string();
    let family = head
        .replace(" input", "")
        .replace(" output", "")
        .replace(" in 16ch", "")
        .replace(" out 16ch", "")
        .replace(" in 16 ch", "")
        .replace(" out 16 ch", "")
        .replace(" in", "")
        .replace(" out", "")
        .trim()
        .to_string();
    Some(family)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    /// Stable host-specific id (e.g. a WASAPI endpoint id).
    pub id: String,
    /// Friendly name as shown by Windows.
    pub name: String,
    pub is_default: bool,
    pub virtual_kind: Option<VirtualKind>,
    /// Best-effort device form factor (speaker, headphones, headset, ...).
    pub device_type: String,
    pub default_sample_rate: Option<u32>,
    pub channels: Option<u16>,
    pub sample_format: Option<String>,
    pub supports_48k: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VirtualCableStatus {
    /// A VB-CABLE playback endpoint ("CABLE Input") exists.
    pub installed: bool,
    /// Suggested output device for the processed voice.
    pub playback_device: Option<DeviceInfo>,
    /// The matching recording endpoint other apps should use as their microphone.
    pub recording_device: Option<DeviceInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceList {
    pub host: String,
    pub inputs: Vec<DeviceInfo>,
    pub outputs: Vec<DeviceInfo>,
    pub virtual_cable: VirtualCableStatus,
}

/// Device selection persisted in settings (id preferred, name as fallback across reboots).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeviceRef {
    pub id: String,
    pub name: String,
}

fn type_name(t: DeviceType) -> &'static str {
    match t {
        DeviceType::Speaker => "speaker",
        DeviceType::Microphone => "microphone",
        DeviceType::Headphones => "headphones",
        DeviceType::Headset => "headset",
        DeviceType::Earpiece => "earpiece",
        DeviceType::Handset => "handset",
        DeviceType::HearingAid => "hearing_aid",
        DeviceType::Dock => "dock",
        DeviceType::Tuner => "tuner",
        DeviceType::Virtual => "virtual",
        _ => "unknown",
    }
}

pub fn format_name(f: SampleFormat) -> String {
    format!("{f:?}").to_lowercase()
}

pub(crate) fn device_name(d: &cpal::Device) -> String {
    d.description()
        .map(|desc| desc.name().to_string())
        .unwrap_or_else(|_| d.to_string())
}

fn describe(d: &cpal::Device, input: bool, default_id: &Option<String>) -> Option<DeviceInfo> {
    let id = d.id().ok()?.to_string();
    let desc = d.description().ok();
    let name = desc
        .as_ref()
        .map(|x| x.name().to_string())
        .unwrap_or_else(|| d.to_string());
    let device_type = desc
        .as_ref()
        .map(|x| type_name(x.device_type()))
        .unwrap_or("unknown")
        .to_string();
    let default_cfg = if input {
        d.default_input_config().ok()
    } else {
        d.default_output_config().ok()
    };
    let supports_48k = if input {
        d.supported_input_configs()
            .map(|mut it| it.any(|r| r.contains_rate(48_000)))
            .unwrap_or(false)
    } else {
        d.supported_output_configs()
            .map(|mut it| it.any(|r| r.contains_rate(48_000)))
            .unwrap_or(false)
    };
    Some(DeviceInfo {
        is_default: default_id.as_deref() == Some(id.as_str()),
        virtual_kind: classify_virtual(&name),
        id,
        name,
        device_type,
        default_sample_rate: default_cfg.as_ref().map(|c| c.sample_rate()),
        channels: default_cfg.as_ref().map(|c| c.channels()),
        sample_format: default_cfg.as_ref().map(|c| format_name(c.sample_format())),
        supports_48k,
    })
}

/// Pick the VB-CABLE pair out of a device list (pure function, unit tested).
pub fn detect_virtual_cable(inputs: &[DeviceInfo], outputs: &[DeviceInfo]) -> VirtualCableStatus {
    let is_vb = |d: &&DeviceInfo| d.virtual_kind == Some(VirtualKind::VbCable);
    // Prefer the plain "CABLE Input" over A/B variants.
    let mut playback: Vec<&DeviceInfo> = outputs.iter().filter(is_vb).collect();
    playback.sort_by_key(|d| {
        let n = d.name.to_lowercase();
        (!n.starts_with("cable input"), n.len())
    });
    let playback = playback.first().cloned().cloned();
    let recording = playback.as_ref().and_then(|p| {
        let fam = cable_family(&p.name);
        let mut candidates: Vec<&DeviceInfo> = inputs
            .iter()
            .filter(is_vb)
            .filter(|i| cable_family(&i.name) == fam && i.name != p.name)
            .collect();
        // Prefer the recording endpoint ("... Output ...").
        candidates.sort_by_key(|d| !d.name.to_lowercase().contains("output"));
        candidates.first().cloned().cloned()
    });
    VirtualCableStatus {
        installed: playback.is_some(),
        playback_device: playback,
        recording_device: recording,
    }
}

/// Enumerate the default host's devices. Never panics; unavailable hosts yield an empty list.
pub fn list_devices() -> DeviceList {
    let host = cpal::default_host();
    let host_name = format!("{:?}", host.id());
    let default_in = host
        .default_input_device()
        .and_then(|d| d.id().ok())
        .map(|i| i.to_string());
    let default_out = host
        .default_output_device()
        .and_then(|d| d.id().ok())
        .map(|i| i.to_string());
    let inputs: Vec<DeviceInfo> = host
        .input_devices()
        .map(|it| it.filter_map(|d| describe(&d, true, &default_in)).collect())
        .unwrap_or_default();
    let outputs: Vec<DeviceInfo> = host
        .output_devices()
        .map(|it| {
            it.filter_map(|d| describe(&d, false, &default_out))
                .collect()
        })
        .unwrap_or_default();
    let virtual_cable = detect_virtual_cable(&inputs, &outputs);
    DeviceList {
        host: host_name,
        inputs,
        outputs,
        virtual_cable,
    }
}

/// Resolve a stored device reference to a live device (by id, then by name).
pub fn find_device(selector: Option<&DeviceRef>, input: bool) -> Option<cpal::Device> {
    let host = cpal::default_host();
    let Some(sel) = selector else {
        return if input {
            host.default_input_device()
        } else {
            host.default_output_device()
        };
    };
    if let Ok(id) = cpal::DeviceId::from_str(&sel.id) {
        if let Some(d) = host.device_by_id(&id) {
            let ok = if input {
                d.supports_input()
            } else {
                d.supports_output()
            };
            if ok {
                return Some(d);
            }
        }
    }
    let list = if input {
        host.input_devices().ok().map(|i| i.collect::<Vec<_>>())
    } else {
        host.output_devices().ok().map(|i| i.collect::<Vec<_>>())
    };
    list?.into_iter().find(|d| device_name(d) == sel.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(name: &str) -> DeviceInfo {
        DeviceInfo {
            id: name.to_string(),
            name: name.to_string(),
            is_default: false,
            virtual_kind: classify_virtual(name),
            device_type: "unknown".into(),
            default_sample_rate: Some(48_000),
            channels: Some(2),
            sample_format: Some("f32".into()),
            supports_48k: true,
        }
    }

    #[test]
    fn recognises_vb_cable_names() {
        for n in [
            "CABLE Input (VB-Audio Virtual Cable)",
            "CABLE Output (VB-Audio Virtual Cable)",
            "CABLE-A Input (VB-Audio Cable A)",
            "CABLE In 16ch (VB-Audio Virtual Cable)",
            "Hi-Fi Cable Input (VB-Audio Hi-Fi Cable)",
        ] {
            assert_eq!(classify_virtual(n), Some(VirtualKind::VbCable), "{n}");
        }
        assert_eq!(
            classify_virtual("VoiceMeeter Input (VB-Audio VoiceMeeter VAIO)"),
            Some(VirtualKind::VoiceMeeter)
        );
        assert_eq!(
            classify_virtual("Line 1 (Virtual Audio Cable)"),
            Some(VirtualKind::Other)
        );
        for n in [
            "Microphone (Realtek(R) Audio)",
            "Speakers (Realtek(R) Audio)",
            "Headset Earphone (HyperX Cloud II)",
            "Cable Modem Speaker",
        ] {
            assert_eq!(classify_virtual(n), None, "{n}");
        }
    }

    #[test]
    fn cable_families_pair_input_and_output() {
        assert_eq!(
            cable_family("CABLE Input (VB-Audio Virtual Cable)"),
            cable_family("CABLE Output (VB-Audio Virtual Cable)")
        );
        assert_ne!(
            cable_family("CABLE-A Input (VB-Audio Cable A)"),
            cable_family("CABLE Output (VB-Audio Virtual Cable)")
        );
        assert_eq!(
            cable_family("CABLE-A Input (VB-Audio Cable A)"),
            cable_family("CABLE-A Output (VB-Audio Cable A)")
        );
        assert_eq!(cable_family("Speakers (Realtek(R) Audio)"), None);
    }

    #[test]
    fn detects_installed_cable_pair() {
        let inputs = vec![
            dev("Microphone (USB Mic)"),
            dev("CABLE-A Output (VB-Audio Cable A)"),
            dev("CABLE Output (VB-Audio Virtual Cable)"),
        ];
        let outputs = vec![
            dev("Speakers (Realtek(R) Audio)"),
            dev("CABLE-A Input (VB-Audio Cable A)"),
            dev("CABLE Input (VB-Audio Virtual Cable)"),
        ];
        let s = detect_virtual_cable(&inputs, &outputs);
        assert!(s.installed);
        assert_eq!(
            s.playback_device.unwrap().name,
            "CABLE Input (VB-Audio Virtual Cable)"
        );
        assert_eq!(
            s.recording_device.unwrap().name,
            "CABLE Output (VB-Audio Virtual Cable)"
        );
    }

    #[test]
    fn hosts_listing_pcms_in_both_directions_still_pair_correctly() {
        // ALSA lists the same PCM names as inputs and outputs.
        let both = vec![
            dev("CABLE Input (VB-Audio Virtual Cable)"),
            dev("CABLE Output (VB-Audio Virtual Cable)"),
        ];
        let s = detect_virtual_cable(&both, &both);
        assert_eq!(
            s.playback_device.unwrap().name,
            "CABLE Input (VB-Audio Virtual Cable)"
        );
        assert_eq!(
            s.recording_device.unwrap().name,
            "CABLE Output (VB-Audio Virtual Cable)"
        );
    }

    #[test]
    fn reports_missing_cable() {
        let s = detect_virtual_cable(&[dev("Microphone (USB Mic)")], &[dev("Speakers (X)")]);
        assert!(!s.installed);
        assert!(s.playback_device.is_none() && s.recording_device.is_none());
    }

    #[test]
    fn enumeration_never_panics() {
        // On CI machines without audio hardware this returns empty lists; it must not fail.
        let list = list_devices();
        assert!(!list.host.is_empty());
        for d in list.inputs.iter().chain(&list.outputs) {
            assert!(!d.id.is_empty());
        }
    }
}
