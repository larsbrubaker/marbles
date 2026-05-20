use marbles_core::ui::MarblesUiState;

const STATE_FILE_NAME: &str = ".marbles-native-state.json";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct NativeWindowState {
    pub inner_width: u32,
    pub inner_height: u32,
    pub outer_x: Option<i32>,
    pub outer_y: Option<i32>,
    pub maximized: bool,
}

impl Default for NativeWindowState {
    fn default() -> Self {
        Self {
            inner_width: 900,
            inner_height: 700,
            outer_x: None,
            outer_y: None,
            maximized: false,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct NativeSavedState {
    pub window: NativeWindowState,
    pub ui: MarblesUiState,
}

impl Default for NativeSavedState {
    fn default() -> Self {
        Self {
            window: NativeWindowState::default(),
            ui: MarblesUiState::default(),
        }
    }
}

impl NativeSavedState {
    pub fn serialize(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn deserialize(s: &str) -> Option<Self> {
        serde_json::from_str(s).ok()
    }
}

pub fn state_file_path() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(STATE_FILE_NAME)))
        .unwrap_or_else(|| std::path::PathBuf::from(STATE_FILE_NAME))
}

pub fn load_state_text() -> Option<String> {
    std::fs::read_to_string(state_file_path()).ok()
}

pub fn save_state_text(text: &str) {
    let _ = std::fs::write(state_file_path(), text);
}
