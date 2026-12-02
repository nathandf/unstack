use std::process::Command;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
pub struct Program {
    pub command: String,
    #[serde(default)]
    pub checks: IndexMap<String, String>,
}

impl Program {
    pub fn validate(&self, name: &str) -> Result<(), String> {
        if self.command.trim().is_empty() {
            return Err(format!("Program '{name}' must define a non-empty command"));
        }
        if self.checks.is_empty() {
            return Err(format!("Program '{name}' must define at least one check"));
        }
        for (check_name, check) in &self.checks {
            if check_name.trim().is_empty() {
                return Err(format!("Program '{name}' has a check with an empty name"));
            }
            if check.trim().is_empty() {
                return Err(format!(
                    "Program check '{check_name}' for '{name}' must not be empty"
                ));
            }
        }
        Ok(())
    }

    pub fn run_check(program_name: &str, check_name: &str, check: &str) -> Result<(), String> {
        let status = Command::new("sh")
            .arg("-c")
            .arg(check)
            .status()
            .map_err(|error| {
                format!("Program check '{check_name}' failed for '{program_name}': {error}")
            })?;
        if status.success() {
            Ok(())
        } else {
            Err(format!(
                "Program check '{check_name}' failed for '{program_name}': command exited with status {status}"
            ))
        }
    }
}
