use std::{
    fmt,
    path::{Path, PathBuf},
};

use crate::stack::{Stack, StackFormat, StackLoader};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackLoadMode {
    Base,
    Effective,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlaySource {
    Explicit,
    Autodetected,
}

impl fmt::Display for OverlaySource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Explicit => formatter.write_str("explicit"),
            Self::Autodetected => formatter.write_str("autodetected"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedOverlay {
    pub name: String,
    pub source: OverlaySource,
}

#[derive(Debug)]
pub struct LoadedStack {
    pub stack: Stack,
    pub stack_path: PathBuf,
    pub applied_overlays: Vec<AppliedOverlay>,
}

#[derive(Debug)]
pub struct RuntimeState {
    stack_loader: StackLoader,
    loaded_stack: Option<LoadedStack>,
    load_mode: Option<StackLoadMode>,
    working_directory: PathBuf,
}

impl RuntimeState {
    pub fn new(stack_loader: StackLoader) -> Result<Self, String> {
        Ok(Self {
            stack_loader,
            loaded_stack: None,
            load_mode: None,
            working_directory: std::env::current_dir()
                .map_err(|error| format!("could not determine working directory: {error}"))?,
        })
    }

    pub fn ensure_stack_loaded(&mut self, mode: StackLoadMode) -> Result<(), String> {
        if let Some(loaded_mode) = self.load_mode {
            return if loaded_mode == mode {
                Ok(())
            } else {
                Err(format!(
                    "The stack is already loaded in {loaded_mode:?} mode and cannot be reloaded in {mode:?} mode"
                ))
            };
        }

        let loaded = match mode {
            StackLoadMode::Base => self
                .stack_loader
                .clone()
                .with_overlays(Vec::new())
                .with_overlay_autodetect(false)
                .load_with_metadata()?,
            StackLoadMode::Effective => self.stack_loader.load_with_metadata()?,
        };
        self.loaded_stack = Some(loaded);
        self.load_mode = Some(mode);
        Ok(())
    }

    pub fn loaded_stack(&self) -> Result<&LoadedStack, String> {
        self.loaded_stack
            .as_ref()
            .ok_or_else(|| "The stack has not been loaded".to_owned())
    }

    pub fn stack(&self) -> Result<&Stack, String> {
        Ok(&self.loaded_stack()?.stack)
    }

    pub fn stack_mut(&mut self) -> Result<&mut Stack, String> {
        self.loaded_stack
            .as_mut()
            .map(|loaded| &mut loaded.stack)
            .ok_or_else(|| "The stack has not been loaded".to_owned())
    }

    pub fn stack_path(&self) -> Result<&Path, String> {
        Ok(&self.loaded_stack()?.stack_path)
    }

    pub fn applied_overlays(&self) -> Result<&[AppliedOverlay], String> {
        Ok(&self.loaded_stack()?.applied_overlays)
    }

    pub fn working_directory(&self) -> &Path {
        &self.working_directory
    }

    pub fn has_selected_overlays(&self) -> bool {
        self.stack_loader.has_selected_overlays()
    }

    pub fn initialize_stack(&self, format: StackFormat) -> Result<PathBuf, String> {
        let existing = self.stack_loader.path()?;
        if existing.exists() {
            return Err(format!("{} already exists", existing.display()));
        }
        StackLoader::for_format(format).initialize()
    }

    pub fn save_base_stack(&self) -> Result<(), String> {
        if self.load_mode != Some(StackLoadMode::Base) {
            return Err("The effective stack cannot be saved as the base stack".to_owned());
        }
        self.stack_loader
            .clone()
            .with_overlays(Vec::new())
            .with_overlay_autodetect(false)
            .save(self.stack()?)
    }

    pub fn print_runtime_context(&self) -> Result<(), String> {
        match self.applied_overlays()? {
            [] => println!("🔎 Using base stack"),
            [overlay] => println!("🔎 Using overlay: {} ({})", overlay.name, overlay.source),
            overlays => {
                let names = overlays
                    .iter()
                    .map(|overlay| overlay.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                println!("🔎 Using overlays: {names} (explicit)");
            }
        }
        Ok(())
    }
}
