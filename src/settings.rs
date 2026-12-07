use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StackSettings {
    #[serde(default, skip_serializing_if = "OverlaySettings::is_default")]
    pub overlays: OverlaySettings,
}

impl StackSettings {
    pub(crate) fn is_empty(&self) -> bool {
        self.overlays.is_default()
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlaySettings {
    #[serde(default = "default_allow_multiple")]
    pub allow_multiple: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autodetect: Option<OverlayAutodetect>,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            allow_multiple: true,
            autodetect: None,
        }
    }
}

impl OverlaySettings {
    pub(crate) fn is_default(&self) -> bool {
        self.allow_multiple && self.autodetect.is_none()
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

const fn default_allow_multiple() -> bool {
    true
}
