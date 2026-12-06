use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize};

use crate::{
    component::{Component, ComponentCommand},
    input::InputDefinition,
    program::Program,
    sequence::Sequence,
    stack::Stack,
};

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overlay {
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub autodetect_checks: Vec<String>,
}

impl Overlay {
    pub fn resolved_path(&self, stack_directory: &Path) -> Result<PathBuf, String> {
        if self.path.as_os_str().is_empty() {
            return Err("Overlay paths must not be empty".to_owned());
        }

        if self.path.is_absolute() {
            Ok(self.path.clone())
        } else {
            Ok(stack_directory.join(&self.path))
        }
    }
}

#[derive(Debug, Default)]
enum OverlayField<T> {
    #[default]
    Missing,
    Present(Option<T>),
}

impl<'de, T> Deserialize<'de> for OverlayField<T>
where
    T: Deserialize<'de>,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Option::<T>::deserialize(deserializer).map(Self::Present)
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ComponentOverlay {
    name: String,
    #[serde(default)]
    description: OverlayField<String>,
    #[serde(default)]
    aliases: Option<Vec<String>>,
    #[serde(default)]
    labels: Option<Vec<String>>,
    #[serde(default)]
    root_dir: OverlayField<String>,
    #[serde(default)]
    commands: IndexMap<String, ComponentCommand>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct StackOverlay {
    #[serde(default)]
    vars: IndexMap<String, String>,
    #[serde(default)]
    inputs: IndexMap<String, InputDefinition>,
    #[serde(default)]
    overlays: IndexMap<String, Overlay>,
    #[serde(default, rename = "path", alias = "paths")]
    paths: IndexMap<String, String>,
    #[serde(default)]
    programs: IndexMap<String, Program>,
    #[serde(default)]
    components: Vec<ComponentOverlay>,
    #[serde(default)]
    sequences: IndexMap<String, Sequence>,
}

impl StackOverlay {
    pub(crate) fn apply(self, stack: &mut Stack) {
        stack.vars.extend(self.vars);
        stack.inputs.extend(self.inputs);
        stack.overlays.extend(self.overlays);
        stack.paths.extend(self.paths);
        stack.programs.extend(self.programs);
        stack.sequences.extend(self.sequences);

        for overlay in self.components {
            if let Some(component) = stack
                .components
                .iter_mut()
                .find(|component| component.name == overlay.name)
            {
                if let OverlayField::Present(description) = overlay.description {
                    component.description = description;
                }
                if let Some(aliases) = overlay.aliases {
                    component.aliases = aliases;
                }
                if let Some(labels) = overlay.labels {
                    component.labels = labels;
                }
                if let OverlayField::Present(root_dir) = overlay.root_dir {
                    component.root_dir = root_dir;
                }
                component.commands.extend(overlay.commands);
            } else {
                stack.components.push(Component {
                    name: overlay.name,
                    description: match overlay.description {
                        OverlayField::Missing => None,
                        OverlayField::Present(description) => description,
                    },
                    aliases: overlay.aliases.unwrap_or_default(),
                    labels: overlay.labels.unwrap_or_default(),
                    root_dir: match overlay.root_dir {
                        OverlayField::Missing => None,
                        OverlayField::Present(root_dir) => root_dir,
                    },
                    commands: overlay.commands,
                });
            }
        }
    }
}
