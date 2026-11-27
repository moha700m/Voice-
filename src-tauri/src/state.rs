use crate::core::Core;
use crate::hotkeys::HotkeyRegistry;
use std::path::PathBuf;
use std::sync::Arc;

/// Managed Tauri state.
pub struct AppState {
    pub core: Arc<Core>,
    pub hotkeys: HotkeyRegistry,
    pub log_path: PathBuf,
}
