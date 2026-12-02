use std::{env, fs, path::Path, process::Command};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::program::Program;

pub(crate) struct ExpandedCommand {
    pub command: String,
    pub programs: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Component {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    pub root_dir: Option<String>,
    #[serde(default)]
    pub commands: IndexMap<String, String>,
}

impl Component {
    pub fn registered(name: String, root_dir: String, aliases: Vec<String>) -> Self {
        Self {
            name,
            description: None,
            aliases,
            labels: Vec::new(),
            root_dir: Some(root_dir),
            commands: IndexMap::new(),
        }
    }

    pub fn name_from_path(path: &Path) -> Result<String, String> {
        let resolved;
        let path = if path.file_name().is_some() {
            path
        } else {
            resolved = fs::canonicalize(path).map_err(|error| {
                format!(
                    "could not determine a component name from '{}': {error}",
                    path.display()
                )
            })?;
            resolved.as_path()
        };

        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| {
                format!(
                    "could not determine a component name from '{}'",
                    path.display()
                )
            })
    }

    pub fn name(&self) -> Result<&str, String> {
        (!self.name.trim().is_empty())
            .then_some(self.name.as_str())
            .ok_or_else(|| "Each component must have a non-empty string name".to_owned())
    }

    pub fn expand_command(
        &self,
        command_name: &str,
        template_vars: &[(String, String)],
    ) -> Result<String, String> {
        self.expand_command_with_context(
            command_name,
            template_vars,
            &IndexMap::new(),
            &IndexMap::new(),
            Path::new("."),
        )
    }

    pub fn expand_command_with_context(
        &self,
        command_name: &str,
        template_vars: &[(String, String)],
        paths: &IndexMap<String, String>,
        programs: &IndexMap<String, Program>,
        stack_directory: &Path,
    ) -> Result<String, String> {
        self.prepare_command_with_context(
            command_name,
            template_vars,
            paths,
            programs,
            stack_directory,
        )
        .map(|expanded| expanded.command)
    }

    pub(crate) fn prepare_command_with_context(
        &self,
        command_name: &str,
        template_vars: &[(String, String)],
        paths: &IndexMap<String, String>,
        programs: &IndexMap<String, Program>,
        stack_directory: &Path,
    ) -> Result<ExpandedCommand, String> {
        let command = self.commands.get(command_name).ok_or_else(|| {
            format!(
                "Command '{command_name}' does not exist for component '{}'",
                self.name
            )
        })?;
        let command = self.replace_command_refs(command.clone());
        let command = self.replace_ref_vars(command);
        let command = self.replace_config_vars(command, template_vars);
        let command = self.replace_env_vars(command)?;
        let command = self.replace_path_vars(command, template_vars, paths, stack_directory)?;
        let (command, programs) =
            self.replace_program_vars(command, template_vars, paths, programs, stack_directory)?;

        self.ensure_variables_replaced(&command, command_name)?;
        Ok(ExpandedCommand { command, programs })
    }

    pub(crate) fn expand_supporting_template(
        &self,
        value: &str,
        template_vars: &[(String, String)],
        paths: &IndexMap<String, String>,
        stack_directory: &Path,
        label: &str,
    ) -> Result<String, String> {
        let value = self.replace_ref_vars(value.to_owned());
        let value = self.replace_config_vars(value, template_vars);
        let value = self.replace_env_vars(value)?;
        let value = self.replace_path_vars(value, template_vars, paths, stack_directory)?;
        let unresolved = Self::unresolved_placeholders(&value);
        if unresolved.is_empty() {
            Ok(value)
        } else {
            Err(format!(
                "{label} has unresolved variables: {}",
                unresolved.join(", ")
            ))
        }
    }

    pub fn execute_shell(command: &str) -> Result<(), String> {
        let status = Command::new("sh")
            .arg("-c")
            .arg(format!("set -e; {command}"))
            .status()
            .map_err(|error| format!("failed to run command: {error}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("command failed with status {status}: {command}"))
        }
    }

    pub fn format_details(&self) -> String {
        let aliases = if self.aliases.is_empty() {
            "None".to_owned()
        } else {
            self.aliases.join(", ")
        };
        let labels = if self.labels.is_empty() {
            "None".to_owned()
        } else {
            self.labels.join(", ")
        };
        let root_dir = self.root_dir.as_deref().unwrap_or("None");
        let description = self.description.as_deref().unwrap_or("None");

        let mut details = format!(
            "Component: {}\nDescription: {description}\nAliases: {aliases}\nLabels: {labels}\nRoot directory: {root_dir}\n\nCommands:",
            self.name
        );

        if self.commands.is_empty() {
            details.push_str("\n  None");
        } else {
            for (name, command) in &self.commands {
                details.push_str(&format!("\n  {name}: {command}"));
            }
        }

        details
    }

    fn replace_command_refs(&self, mut command: String) -> String {
        for (key, value) in &self.commands {
            command = command.replace(&format!("{{{{ self.commands.{key} }}}}"), value);
        }
        command
    }

    fn replace_ref_vars(&self, mut command: String) -> String {
        command = command.replace("{{ self.name }}", &self.name);
        if let Some(root_dir) = &self.root_dir {
            command = command.replace("{{ self.rootDir }}", root_dir);
        }
        command
    }

    fn replace_config_vars(
        &self,
        mut command: String,
        template_vars: &[(String, String)],
    ) -> String {
        for (key, value) in template_vars {
            command = command.replace(&format!("{{{{ vars.{key} }}}}"), value);
        }
        command
    }

    fn replace_env_vars(&self, mut value: String) -> Result<String, String> {
        for (placeholder, expression) in Self::placeholders(&value) {
            let Some(key) = expression.strip_prefix("env.") else {
                continue;
            };
            if key.is_empty() {
                return Err("Environment variable references must include a key".to_owned());
            }
            let replacement = env::var(key)
                .map_err(|error| format!("Environment variable '{key}' is unavailable: {error}"))?;
            value = value.replace(&placeholder, &replacement);
        }
        Ok(value)
    }

    fn replace_path_vars(
        &self,
        mut command: String,
        template_vars: &[(String, String)],
        paths: &IndexMap<String, String>,
        stack_directory: &Path,
    ) -> Result<String, String> {
        for (placeholder, expression) in Self::placeholders(&command) {
            let Some(name) = expression.strip_prefix("paths.") else {
                continue;
            };
            if name.is_empty() {
                return Err("Path references must include a name".to_owned());
            }
            let configured = paths.get(name).ok_or_else(|| {
                format!("Path '{name}' is not defined in the top-level 'path' field")
            })?;
            let configured = self.replace_ref_vars(configured.clone());
            let configured = self.replace_config_vars(configured, template_vars);
            let configured = self.replace_env_vars(configured)?;
            let unresolved = Self::placeholders(&configured);
            if !unresolved.is_empty() {
                return Err(format!(
                    "Path '{name}' has unresolved variables: {}",
                    unresolved
                        .into_iter()
                        .map(|(placeholder, _)| placeholder)
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }

            let configured_path = Path::new(&configured);
            let resolved = if configured_path.is_absolute() {
                configured_path.to_path_buf()
            } else {
                stack_directory.join(configured_path)
            };
            let resolved = fs::canonicalize(&resolved).map_err(|error| {
                format!(
                    "Path '{name}' does not reference an existing file or directory ('{}'): {error}",
                    resolved.display()
                )
            })?;
            command = command.replace(&placeholder, &resolved.to_string_lossy());
        }
        Ok(command)
    }

    fn replace_program_vars(
        &self,
        mut command: String,
        template_vars: &[(String, String)],
        paths: &IndexMap<String, String>,
        programs: &IndexMap<String, Program>,
        stack_directory: &Path,
    ) -> Result<(String, Vec<String>), String> {
        let mut referenced = Vec::new();
        for (placeholder, expression) in Self::placeholders(&command) {
            let Some(name) = expression.strip_prefix("programs.") else {
                continue;
            };
            if name.is_empty() {
                return Err("Program references must include a name".to_owned());
            }
            let program = programs.get(name).ok_or_else(|| {
                format!("Program '{name}' is not defined in the top-level 'programs' field")
            })?;
            program.validate(name)?;
            let program_command = self.expand_supporting_template(
                &program.command,
                template_vars,
                paths,
                stack_directory,
                &format!("Command for program '{name}'"),
            )?;
            command = command.replace(&placeholder, &program_command);
            if !referenced.iter().any(|referenced| referenced == name) {
                referenced.push(name.to_owned());
            }
        }
        Ok((command, referenced))
    }

    fn placeholders(value: &str) -> Vec<(String, String)> {
        let mut placeholders = Vec::new();
        let mut remaining = value;

        while let Some(start) = remaining.find("{{") {
            let after_opening = &remaining[start + 2..];
            let Some(end) = after_opening.find("}}") else {
                break;
            };
            let contents = &after_opening[..end];
            placeholders.push((format!("{{{{{contents}}}}}"), contents.trim().to_owned()));
            remaining = &after_opening[end + 2..];
        }

        placeholders
    }

    fn ensure_variables_replaced(&self, command: &str, command_name: &str) -> Result<(), String> {
        let unresolved = Self::unresolved_placeholders(command);

        if unresolved.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "Command '{command_name}' for component '{}' has unresolved variables: {}",
                self.name,
                unresolved.join(", ")
            ))
        }
    }

    fn unresolved_placeholders(value: &str) -> Vec<String> {
        let mut unresolved = Vec::new();
        let mut remaining = value;

        while let Some(start) = remaining.find("{{") {
            let after_opening = &remaining[start + 2..];
            let Some(end) = after_opening.find("}}") else {
                unresolved.push(remaining[start..].to_owned());
                break;
            };
            let placeholder = format!("{{{{{}}}}}", &after_opening[..end]);
            if !unresolved.contains(&placeholder) {
                unresolved.push(placeholder);
            }
            remaining = &after_opening[end + 2..];
        }

        unresolved
    }
}
