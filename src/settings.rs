use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StackSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay_autodetect: Option<OverlayAutodetect>,
}

impl StackSettings {
    pub(crate) fn is_empty(&self) -> bool {
        self.overlay_autodetect.is_none()
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayAutodetect {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_required")]
    pub required: bool,
}

impl Default for OverlayAutodetect {
    fn default() -> Self {
        Self {
            enabled: false,
            required: true,
        }
    }
}

const fn default_required() -> bool {
    true
}
