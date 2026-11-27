//! Print the audio devices the engine can see and whether VB-CABLE is installed.
//!
//! `cargo run -p vs-engine --example list_devices`

fn main() {
    let list = vs_engine::list_devices();
    println!("host: {}", list.host);
    println!("\ninputs:");
    for d in &list.inputs {
        println!(
            "  {} {} [{} Hz, {} ch, {}] {:?}",
            if d.is_default { "*" } else { " " },
            d.name,
            d.default_sample_rate.unwrap_or(0),
            d.channels.unwrap_or(0),
            d.sample_format.as_deref().unwrap_or("?"),
            d.virtual_kind
        );
    }
    println!("\noutputs:");
    for d in &list.outputs {
        println!(
            "  {} {} [{} Hz, {} ch, {}] {:?}",
            if d.is_default { "*" } else { " " },
            d.name,
            d.default_sample_rate.unwrap_or(0),
            d.channels.unwrap_or(0),
            d.sample_format.as_deref().unwrap_or("?"),
            d.virtual_kind
        );
    }
    let vc = &list.virtual_cable;
    println!(
        "\nVB-CABLE: {}",
        if vc.installed {
            format!(
                "installed — send to '{}', other apps record from '{}'",
                vc.playback_device
                    .as_ref()
                    .map(|d| d.name.as_str())
                    .unwrap_or("?"),
                vc.recording_device
                    .as_ref()
                    .map(|d| d.name.as_str())
                    .unwrap_or("?")
            )
        } else {
            "not installed (https://vb-audio.com/Cable/)".into()
        }
    );
}
