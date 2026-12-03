use std::collections::HashMap;

use dialoguer::{Input as TextInput, Select};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputDefinition {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub nullable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choices: Option<Vec<String>>,
}

impl InputDefinition {
    pub fn validate(&self, name: &str) -> Result<(), String> {
        if name.trim().is_empty() {
            return Err("Input names must not be empty".to_owned());
        }
        if let Some(choices) = &self.choices {
            if choices.is_empty() && !self.nullable {
                return Err(format!(
                    "Input '{name}' must define at least one choice or be nullable"
                ));
            }
            if choices.iter().any(|choice| choice.is_empty()) {
                return Err(format!("Input '{name}' choices must not be empty"));
            }
            let mut unique = std::collections::HashSet::new();
            if choices.iter().any(|choice| !unique.insert(choice)) {
                return Err(format!("Input '{name}' choices must be unique"));
            }
        }
        Ok(())
    }

    fn validate_value(&self, name: &str, value: &str) -> Result<(), String> {
        if value.is_empty() {
            return if self.nullable {
                Ok(())
            } else {
                Err(format!("Input '{name}' cannot be empty"))
            };
        }
        if let Some(choices) = &self.choices
            && !choices.iter().any(|choice| choice == value)
        {
            return Err(format!(
                "Invalid value '{value}' for input '{name}'. Expected one of: {}",
                choices.join(", ")
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct InputOptions {
    pub interactive: bool,
    pub arguments: IndexMap<String, String>,
}

impl InputOptions {
    pub fn from_cli(interactive: bool, arguments: &[String]) -> Result<Self, String> {
        if !arguments.len().is_multiple_of(2) {
            return Err("Each --arg requires a key and value".to_owned());
        }
        let mut values = IndexMap::new();
        for pair in arguments.chunks_exact(2) {
            if pair[0].trim().is_empty() {
                return Err("Input argument keys must not be empty".to_owned());
            }
            values.insert(pair[0].clone(), pair[1].clone());
        }
        Ok(Self {
            interactive,
            arguments: values,
        })
    }
}

#[derive(Debug, Default)]
pub(crate) struct InputResolver {
    options: InputOptions,
    validation: bool,
    global_values: HashMap<String, String>,
    command_values: HashMap<(String, String, String), String>,
}

impl InputResolver {
    pub(crate) fn new(options: InputOptions) -> Self {
        Self {
            options,
            ..Self::default()
        }
    }

    pub(crate) fn for_validation() -> Self {
        Self {
            validation: true,
            ..Self::default()
        }
    }

    pub(crate) fn resolve_global(
        &mut self,
        name: &str,
        definition: &InputDefinition,
    ) -> Result<String, String> {
        if let Some(value) = self.global_values.get(name) {
            return Ok(value.clone());
        }
        definition.validate(name)?;
        let qualified = format!("inputs.{name}");
        let value = self.resolve(name, definition, &[&qualified, name])?;
        self.global_values.insert(name.to_owned(), value.clone());
        Ok(value)
    }

    pub(crate) fn resolve_command(
        &mut self,
        component: &str,
        command: &str,
        name: &str,
        definition: &InputDefinition,
    ) -> Result<String, String> {
        let cache_key = (component.to_owned(), command.to_owned(), name.to_owned());
        if let Some(value) = self.command_values.get(&cache_key) {
            return Ok(value.clone());
        }
        definition.validate(name)?;
        let qualified = format!("self.inputs.{name}");
        let value = self.resolve(name, definition, &[&qualified, name])?;
        self.command_values.insert(cache_key, value.clone());
        Ok(value)
    }

    fn resolve(
        &self,
        name: &str,
        definition: &InputDefinition,
        argument_keys: &[&str],
    ) -> Result<String, String> {
        if self.validation {
            return Ok(definition
                .choices
                .as_ref()
                .and_then(|choices| choices.first())
                .cloned()
                .unwrap_or_default());
        }
        if let Some(value) = argument_keys
            .iter()
            .find_map(|key| self.options.arguments.get(*key))
        {
            definition.validate_value(name, value)?;
            return Ok(value.clone());
        }
        if self.options.interactive {
            return Self::prompt(name, definition);
        }
        if definition.nullable {
            Ok(String::new())
        } else {
            Err(format!(
                "Input '{name}' is required. Provide --arg {name} <value> or use --interactive"
            ))
        }
    }

    fn prompt(name: &str, definition: &InputDefinition) -> Result<String, String> {
        let prompt = match definition
            .description
            .as_deref()
            .filter(|description| !description.trim().is_empty())
        {
            Some(description) => format!("{name}: {description}"),
            None => name.to_owned(),
        };

        if let Some(choices) = &definition.choices {
            let mut items = choices.clone();
            if definition.nullable {
                items.push("-- None --".to_owned());
            }
            let selection = Select::new()
                .with_prompt(prompt)
                .items(&items)
                .default(0)
                .interact()
                .map_err(|error| format!("could not read input '{name}': {error}"))?;
            if definition.nullable && selection == choices.len() {
                Ok(String::new())
            } else {
                Ok(choices[selection].clone())
            }
        } else {
            TextInput::<String>::new()
                .with_prompt(prompt)
                .allow_empty(definition.nullable)
                .interact_text()
                .map_err(|error| format!("could not read input '{name}': {error}"))
        }
    }
}
