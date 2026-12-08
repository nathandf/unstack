use std::{
    collections::{HashMap, HashSet},
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

use clap::ValueEnum;
use clap_complete::CompletionCandidate;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::{
    component::{CommandContext, Component, ExpandedCommand},
    input::{InputDefinition, InputOptions, InputResolver},
    overlay::{Overlay, StackOverlay},
    program::Program,
    runtime::{AppliedOverlay, LoadedStack, OverlaySource},
    sequence::{Callable, ExecutionOutcome, ExecutionReport, RunOptions, Sequence},
    settings::StackSettings,
};

pub const STACK_FILE_NAME: &str = "stack.json";
pub const STACK_YAML_FILE_NAME: &str = "stack.yaml";
pub const STACK_YML_FILE_NAME: &str = "stack.yml";
pub const STACK_FILE_NAMES: [&str; 3] =
    [STACK_FILE_NAME, STACK_YAML_FILE_NAME, STACK_YML_FILE_NAME];

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StackFormat {
    Json,
    Yaml,
}

impl StackFormat {
    fn file_name(self) -> &'static str {
        match self {
            Self::Json => STACK_FILE_NAME,
            Self::Yaml => STACK_YAML_FILE_NAME,
        }
    }

    fn from_path(path: &Path) -> Result<Self, String> {
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("json") => Ok(Self::Json),
            Some("yaml" | "yml") => Ok(Self::Yaml),
            _ => Err(format!(
                "Unsupported stack file format for '{}'. Expected .json, .yaml, or .yml",
                path.display()
            )),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Stack {
    #[serde(default, skip_serializing_if = "StackSettings::is_empty")]
    pub config: StackSettings,
    #[serde(default)]
    pub vars: IndexMap<String, String>,
    #[serde(default)]
    pub inputs: IndexMap<String, InputDefinition>,
    #[serde(default)]
    pub overlays: IndexMap<String, Overlay>,
    #[serde(default, rename = "path", alias = "paths")]
    pub paths: IndexMap<String, String>,
    #[serde(default)]
    pub programs: IndexMap<String, Program>,
    #[serde(default)]
    pub components: Vec<Component>,
    #[serde(default)]
    pub sequences: IndexMap<String, Sequence>,
    #[serde(skip)]
    stack_directory: PathBuf,
}

struct ExecutionFailure {
    command_failure: bool,
    result_index: usize,
}

impl ExecutionFailure {
    fn definition(result_index: usize) -> Self {
        Self {
            command_failure: false,
            result_index,
        }
    }

    fn command(result_index: usize) -> Self {
        Self {
            command_failure: true,
            result_index,
        }
    }
}

impl Stack {
    pub fn resolved_overlay_path(&self, name: &str) -> Result<PathBuf, String> {
        let overlay = self
            .overlays
            .get(name)
            .ok_or_else(|| format!("Overlay '{name}' is not defined"))?;
        overlay
            .resolved_path(&self.stack_directory)
            .map_err(|error| format!("Invalid overlay '{name}': {error}"))
    }

    pub fn autodetect_overlay(&self) -> Result<Option<String>, String> {
        let Some(settings) = self
            .config
            .overlays
            .autodetect
            .as_ref()
            .filter(|settings| settings.enabled)
        else {
            return Ok(None);
        };

        let matches = self.detect_overlays()?;
        match matches.as_slice() {
            [name] => Ok(Some(name.clone())),
            [] if settings.required => {
                Err("Overlay autodetection did not match any configured overlay".to_owned())
            }
            [] => Ok(None),
            _ => Err(format!(
                "Overlay autodetection matched multiple overlays: {}. Select one explicitly with --overlay",
                matches.join(", ")
            )),
        }
    }

    pub fn detect_overlays(&self) -> Result<Vec<String>, String> {
        let mut matches = Vec::new();
        for (name, overlay) in &self.overlays {
            if overlay.autodetect_checks.is_empty() {
                continue;
            }

            let mut matched = true;
            for check in &overlay.autodetect_checks {
                if check.trim().is_empty() {
                    return Err(format!(
                        "Autodetect checks for overlay '{name}' must be non-empty commands"
                    ));
                }
                let output = Command::new("sh")
                    .arg("-c")
                    .arg(check)
                    .current_dir(&self.stack_directory)
                    .output()
                    .map_err(|error| {
                        format!("Could not run autodetect check for overlay '{name}': {error}")
                    })?;
                match output.status.code() {
                    Some(0) => {}
                    Some(1) => {
                        matched = false;
                        break;
                    }
                    Some(code) => {
                        let stderr = String::from_utf8_lossy(&output.stderr);
                        let detail = stderr.trim();
                        let detail = if detail.is_empty() {
                            String::new()
                        } else {
                            format!(": {detail}")
                        };
                        return Err(format!(
                            "Autodetect check for overlay '{name}' exited with status {code}: {check}{detail}"
                        ));
                    }
                    None => {
                        return Err(format!(
                            "Autodetect check for overlay '{name}' was terminated: {check}"
                        ));
                    }
                }
            }
            if matched {
                matches.push(name.clone());
            }
        }
        Ok(matches)
    }

    pub fn template_vars(&self) -> Vec<(String, String)> {
        self.vars
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    }

    pub fn expand_component_command(
        &self,
        component: &Component,
        command_name: &str,
        template_vars: &[(String, String)],
    ) -> Result<String, String> {
        let mut input_resolver = InputResolver::default();
        let context = CommandContext {
            template_vars,
            paths: &self.paths,
            programs: &self.programs,
            global_inputs: &self.inputs,
            stack_directory: &self.stack_directory,
        };
        component.expand_command_with_context(command_name, &context, &mut input_resolver)
    }

    pub(crate) fn prepare_component_command(
        &self,
        component: &Component,
        command_name: &str,
        template_vars: &[(String, String)],
        input_resolver: &mut InputResolver,
    ) -> Result<ExpandedCommand, String> {
        let context = CommandContext {
            template_vars,
            paths: &self.paths,
            programs: &self.programs,
            global_inputs: &self.inputs,
            stack_directory: &self.stack_directory,
        };
        component.prepare_command_with_context(command_name, &context, input_resolver)
    }

    pub(crate) fn input_resolver(&self, options: InputOptions) -> Result<InputResolver, String> {
        for key in options.arguments.keys() {
            let known = if let Some(name) = key.strip_prefix("inputs.") {
                self.inputs.contains_key(name)
            } else if let Some(name) = key.strip_prefix("self.inputs.") {
                self.components.iter().any(|component| {
                    component.commands.values().any(|command| {
                        command
                            .inputs()
                            .is_some_and(|inputs| inputs.contains_key(name))
                    })
                })
            } else {
                self.inputs.contains_key(key)
                    || self.components.iter().any(|component| {
                        component.commands.values().any(|command| {
                            command
                                .inputs()
                                .is_some_and(|inputs| inputs.contains_key(key))
                        })
                    })
            };
            if !known {
                return Err(format!("Unknown input argument '{key}'"));
            }
        }
        Ok(InputResolver::new(options))
    }

    fn validate_program_checks(
        &self,
        component: &Component,
        program_names: &[String],
        template_vars: &[(String, String)],
    ) -> Result<(), String> {
        for program_name in program_names {
            let program = self
                .programs
                .get(program_name)
                .expect("expanded programs must exist");
            for (check_name, check) in &program.checks {
                component.expand_supporting_template(
                    check,
                    template_vars,
                    &self.paths,
                    &self.stack_directory,
                    &format!("Program check '{check_name}' for '{program_name}'"),
                )?;
            }
        }
        Ok(())
    }

    pub(crate) fn run_program_checks(
        &self,
        component: &Component,
        program_names: &[String],
        template_vars: &[(String, String)],
        checked_programs: &mut HashSet<String>,
        verbose: bool,
    ) -> Result<(), String> {
        for program_name in program_names {
            if checked_programs.contains(program_name) {
                continue;
            }
            let program = self
                .programs
                .get(program_name)
                .expect("expanded programs must exist");
            for (check_name, check) in &program.checks {
                let check = component.expand_supporting_template(
                    check,
                    template_vars,
                    &self.paths,
                    &self.stack_directory,
                    &format!("Program check '{check_name}' for '{program_name}'"),
                )?;
                if verbose {
                    println!("🔎 Checking ({program_name}.{check_name}): {check}");
                }
                Program::run_check(program_name, check_name, &check)?;
            }
            checked_programs.insert(program_name.clone());
        }
        Ok(())
    }

    pub fn component_name_candidates(&self, current: &std::ffi::OsStr) -> Vec<String> {
        let current = current.to_string_lossy();
        self.components
            .iter()
            .filter(|component| component.name.starts_with(current.as_ref()))
            .map(|component| component.name.clone())
            .collect()
    }

    pub fn sequence_name_candidates(&self, current: &std::ffi::OsStr) -> Vec<String> {
        let current = current.to_string_lossy();
        self.sequences
            .iter()
            .flat_map(|(name, sequence)| std::iter::once(name).chain(sequence.aliases.iter()))
            .filter(|name| name.starts_with(current.as_ref()))
            .cloned()
            .collect()
    }

    fn sequence_identifiers(&self) -> Result<HashMap<&str, &str>, String> {
        let mut identifiers = HashMap::new();
        for (name, sequence) in &self.sequences {
            if name.trim().is_empty() {
                return Err("Sequence names must be non-empty strings".to_owned());
            }
            for identifier in std::iter::once(name.as_str())
                .chain(sequence.aliases.iter().map(|alias| alias.as_str()))
            {
                if identifier.trim().is_empty() {
                    return Err(format!(
                        "Aliases for sequence '{name}' must be non-empty strings"
                    ));
                }
                if let Some(existing) = identifiers.insert(identifier, name.as_str()) {
                    return Err(format!(
                        "Sequence identifier '{identifier}' is duplicated by sequences '{existing}' and '{name}'"
                    ));
                }
            }
        }
        Ok(identifiers)
    }

    pub fn resolve_sequence(&self, identifier: &str) -> Result<(&str, &Sequence), String> {
        let identifiers = self.sequence_identifiers()?;
        let name = identifiers
            .get(identifier)
            .copied()
            .ok_or_else(|| format!("Sequence '{identifier}' does not exist"))?;
        Ok((name, &self.sequences[name]))
    }

    pub fn resolve_components(
        &self,
        requested_identifiers: &[String],
    ) -> Result<Vec<&Component>, String> {
        let mut identifier_map: HashMap<&str, &Component> = HashMap::new();
        let mut identifier_order = Vec::new();

        for component in &self.components {
            let name = component.name()?;
            let identifiers =
                std::iter::once(Ok(name)).chain(component.aliases.iter().map(|alias| {
                    (!alias.trim().is_empty())
                        .then_some(alias.as_str())
                        .ok_or_else(|| {
                            format!("Aliases for component '{name}' must be non-empty strings")
                        })
                }));

            for identifier in identifiers {
                let identifier = identifier?;
                if let Some(existing) = identifier_map.insert(identifier, component) {
                    return Err(format!(
                        "Component identifier '{identifier}' is duplicated by components '{}' and '{name}'",
                        existing.name()?
                    ));
                }
                identifier_order.push(identifier);
            }
        }

        if requested_identifiers.is_empty() {
            return Ok(self.components.iter().collect());
        }

        let mut selected_names = HashSet::new();
        for requested in requested_identifiers {
            let component = identifier_map.get(requested.as_str()).ok_or_else(|| {
                format!(
                    "Invalid component. Expected one of: {identifier_order:?}. Received: '{requested}'"
                )
            })?;
            selected_names.insert(component.name()?);
        }

        Ok(self
            .components
            .iter()
            .filter(|component| {
                component
                    .name()
                    .is_ok_and(|name| selected_names.contains(name))
            })
            .collect())
    }

    pub fn validate_component_identifiers(&self) -> Result<(), String> {
        if self.components.is_empty() {
            return Err(
                "Invalid stack file. The components property must be a non-empty array of component objects".to_owned(),
            );
        }
        self.resolve_components(&[])?;
        Ok(())
    }

    pub fn validate(&self) -> Result<(), String> {
        for (name, overlay) in &self.overlays {
            if name.trim().is_empty() {
                return Err("Overlay names must not be empty".to_owned());
            }
            self.resolved_overlay_path(name)?;
            if overlay
                .autodetect_checks
                .iter()
                .any(|check| check.trim().is_empty())
            {
                return Err(format!(
                    "Autodetect checks for overlay '{name}' must be non-empty commands"
                ));
            }
        }
        self.validate_component_identifiers()?;
        self.sequence_identifiers()?;
        for (name, input) in &self.inputs {
            input.validate(name)?;
        }
        let template_vars = self.template_vars();
        let mut input_resolver = InputResolver::for_validation();

        for component in &self.components {
            for command_name in component.commands.keys() {
                if let Some(confirmation) = component.commands[command_name].confirmation() {
                    confirmation.validate().map_err(|error| {
                        format!(
                            "Invalid confirmation for command '{}.{command_name}': {error}",
                            component.name
                        )
                    })?;
                }
                if let Some(inputs) = component.commands[command_name].inputs() {
                    for (name, input) in inputs {
                        input.validate(name)?;
                    }
                }
                let expanded = self.prepare_component_command(
                    component,
                    command_name,
                    &template_vars,
                    &mut input_resolver,
                )?;
                self.validate_program_checks(component, &expanded.programs, &template_vars)?;
            }
        }

        for (sequence_name, sequence) in &self.sequences {
            if let Some(confirmation) = &sequence.confirmation {
                confirmation.validate().map_err(|error| {
                    format!("Invalid confirmation for sequence '{sequence_name}': {error}")
                })?;
            }
            self.validate_sequence(sequence_name, &mut Vec::new())?;
        }

        Ok(())
    }

    pub fn run_callables(&self, callables: &[Callable]) -> Result<(), String> {
        self.run_callables_with_options(callables, RunOptions::default())
    }

    pub fn run_callables_with_options(
        &self,
        callables: &[Callable],
        options: RunOptions,
    ) -> Result<(), String> {
        let report = self.execute_callables(callables, options);
        match report.first_failure() {
            Some(error) => Err(error.to_owned()),
            None => Ok(()),
        }
    }

    pub fn execute_callables(
        &self,
        callables: &[Callable],
        options: RunOptions,
    ) -> ExecutionReport {
        self.execute_callables_with_inputs(callables, options, InputOptions::default())
    }

    pub fn execute_callables_with_inputs(
        &self,
        callables: &[Callable],
        options: RunOptions,
        input_options: InputOptions,
    ) -> ExecutionReport {
        let mut active_sequences = Vec::new();
        let mut checked_programs = HashSet::new();
        let mut report = ExecutionReport::default();
        let mut input_resolver = match self.input_resolver(input_options) {
            Ok(resolver) => resolver,
            Err(error) => {
                report.push("inputs".to_owned(), &[], ExecutionOutcome::Failed(error));
                return report;
            }
        };
        for (index, callable) in callables.iter().enumerate() {
            if self
                .execute_callable(
                    callable,
                    &mut active_sequences,
                    &mut checked_programs,
                    &mut input_resolver,
                    options,
                    &mut report,
                )
                .is_err()
            {
                let mut skipped_sequences = Vec::new();
                for remaining in &callables[index + 1..] {
                    self.mark_skipped(remaining, &[], &mut skipped_sequences, &mut report);
                }
                break;
            }
        }
        report
    }

    pub fn register(&mut self, component: Component) -> Result<(), String> {
        if !self.components.is_empty() {
            self.resolve_components(&[])?;
        }

        self.components.push(component);
        if let Err(error) = self.validate_component_identifiers() {
            self.components.pop();
            return Err(error);
        }
        Ok(())
    }

    pub fn unregister(&mut self, value: &str, by_path: bool) -> Result<Component, String> {
        self.validate_component_identifiers()?;

        let matches: Vec<usize> = self
            .components
            .iter()
            .enumerate()
            .filter_map(|(index, component)| {
                let is_match = if by_path {
                    component.root_dir.as_deref() == Some(value)
                } else {
                    component.name == value
                };
                is_match.then_some(index)
            })
            .collect();

        match matches.as_slice() {
            [] if by_path => Err(format!("No component has rootDir '{value}'")),
            [] => Err(format!("No component is named '{value}'")),
            [index] => Ok(self.components.remove(*index)),
            _ => Err(format!(
                "Multiple components have rootDir '{value}'; unregister them by name"
            )),
        }
    }

    fn execute_callable(
        &self,
        callable: &Callable,
        active_sequences: &mut Vec<String>,
        checked_programs: &mut HashSet<String>,
        input_resolver: &mut InputResolver,
        options: RunOptions,
        report: &mut ExecutionReport,
    ) -> Result<(), ExecutionFailure> {
        match callable {
            Callable::Sequence(sequence_name) => self.execute_sequence(
                sequence_name,
                active_sequences,
                checked_programs,
                input_resolver,
                options,
                report,
            ),
            Callable::Component {
                component: component_name,
                command: command_name,
            } => {
                let component = match self.resolve_component(component_name) {
                    Ok(component) => component,
                    Err(error) => {
                        let index = report.push(
                            format!("{component_name}.{command_name}"),
                            active_sequences,
                            ExecutionOutcome::Failed(error.clone()),
                        );
                        return Err(ExecutionFailure::definition(index));
                    }
                };
                let expanded = match self.prepare_component_command(
                    component,
                    command_name,
                    &self.template_vars(),
                    input_resolver,
                ) {
                    Ok(expanded) => expanded,
                    Err(error) => {
                        let index = report.push(
                            format!("{}.{command_name}", component.name),
                            active_sequences,
                            ExecutionOutcome::Failed(error.clone()),
                        );
                        return Err(ExecutionFailure::definition(index));
                    }
                };
                let callable_name = format!("{}.{command_name}", component.name);
                if options.dry_run {
                    println!("🧪 Would run ({callable_name}): {}", expanded.command);
                }
                if options.dry_run {
                    report.push(callable_name, active_sequences, ExecutionOutcome::WouldRun);
                    Ok(())
                } else {
                    if let Some(confirmation) = &expanded.confirmation {
                        match confirmation.prompt("command", &callable_name) {
                            Ok(true) => {}
                            Ok(false) => {
                                report.push(
                                    callable_name,
                                    active_sequences,
                                    ExecutionOutcome::Skipped,
                                );
                                return Ok(());
                            }
                            Err(error) => {
                                let index = report.push(
                                    callable_name,
                                    active_sequences,
                                    ExecutionOutcome::Failed(error),
                                );
                                return Err(ExecutionFailure::definition(index));
                            }
                        }
                    }
                    if let Err(error) = self.run_program_checks(
                        component,
                        &expanded.programs,
                        &self.template_vars(),
                        checked_programs,
                        options.verbose,
                    ) {
                        let index = report.push(
                            callable_name,
                            active_sequences,
                            ExecutionOutcome::Failed(error),
                        );
                        return Err(ExecutionFailure::definition(index));
                    }
                    if options.verbose {
                        println!("🚀 Running ({callable_name}): {}", expanded.command);
                    }
                    match Component::execute_shell(&expanded.command) {
                        Ok(()) => {
                            report.push(
                                callable_name,
                                active_sequences,
                                ExecutionOutcome::Succeeded,
                            );
                            Ok(())
                        }
                        Err(error) => {
                            let index = report.push(
                                callable_name,
                                active_sequences,
                                ExecutionOutcome::Failed(error.clone()),
                            );
                            Err(ExecutionFailure::command(index))
                        }
                    }
                }
            }
        }
    }

    fn execute_sequence(
        &self,
        sequence_name: &str,
        active_sequences: &mut Vec<String>,
        checked_programs: &mut HashSet<String>,
        input_resolver: &mut InputResolver,
        options: RunOptions,
        report: &mut ExecutionReport,
    ) -> Result<(), ExecutionFailure> {
        let requested_name = sequence_name;
        let (sequence_name, sequence) = match self.resolve_sequence(requested_name) {
            Ok(resolved) => resolved,
            Err(error) => {
                let index = report.push(
                    format!("sequence.{requested_name}"),
                    active_sequences,
                    ExecutionOutcome::Failed(error),
                );
                return Err(ExecutionFailure::definition(index));
            }
        };
        if let Some(position) = active_sequences
            .iter()
            .position(|active| active == sequence_name)
        {
            let mut cycle = active_sequences[position..].to_vec();
            cycle.push(sequence_name.to_owned());
            let error = format!("Sequence cycle detected: {}", cycle.join(" -> "));
            let index = report.push(
                format!("sequence.{sequence_name}"),
                active_sequences,
                ExecutionOutcome::Failed(error.clone()),
            );
            return Err(ExecutionFailure::definition(index));
        }

        if !options.dry_run
            && let Some(confirmation) = &sequence.confirmation
        {
            match confirmation.prompt("sequence", sequence_name) {
                Ok(true) => {}
                Ok(false) => {
                    let sequence_path = active_sequences
                        .iter()
                        .cloned()
                        .chain(std::iter::once(sequence_name.to_owned()))
                        .collect::<Vec<_>>();
                    let mut skipped_sequences = sequence_path.clone();
                    for callable in &sequence.callables {
                        self.mark_skipped(callable, &sequence_path, &mut skipped_sequences, report);
                    }
                    return Ok(());
                }
                Err(error) => {
                    let index = report.push(
                        format!("sequence.{sequence_name}"),
                        active_sequences,
                        ExecutionOutcome::Failed(error),
                    );
                    return Err(ExecutionFailure::definition(index));
                }
            }
        }

        let show_progress = options.verbose || options.dry_run;
        if show_progress {
            println!("▶️  Starting sequence: {sequence_name}");
        }
        active_sequences.push(sequence_name.to_owned());
        let mut failure = None;
        for (index, callable) in sequence.callables.iter().enumerate() {
            if let Err(error) = self.execute_callable(
                callable,
                active_sequences,
                checked_programs,
                input_resolver,
                options,
                report,
            ) {
                if sequence.continue_on_error.unwrap_or(false) && error.command_failure {
                    report.allow_failure(error.result_index);
                } else {
                    let mut skipped_sequences = active_sequences.clone();
                    for remaining in &sequence.callables[index + 1..] {
                        self.mark_skipped(
                            remaining,
                            active_sequences,
                            &mut skipped_sequences,
                            report,
                        );
                    }
                    failure = Some(error);
                    break;
                }
            }
        }
        active_sequences.pop();
        if show_progress {
            if failure.is_none() {
                println!("🏁 Finished sequence: {sequence_name}");
            } else {
                eprintln!("❌ Failed sequence: {sequence_name}");
            }
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn mark_skipped(
        &self,
        callable: &Callable,
        sequence_path: &[String],
        active_sequences: &mut Vec<String>,
        report: &mut ExecutionReport,
    ) {
        match callable {
            Callable::Component { component, command } => {
                let component = self
                    .resolve_component(component)
                    .map(|component| component.name.as_str())
                    .unwrap_or(component);
                report.push(
                    format!("{component}.{command}"),
                    sequence_path,
                    ExecutionOutcome::Skipped,
                );
            }
            Callable::Sequence(sequence_name) => {
                let (sequence_name, sequence) = match self.resolve_sequence(sequence_name) {
                    Ok(resolved) => resolved,
                    Err(_) => {
                        report.push(
                            format!("sequence.{sequence_name}"),
                            sequence_path,
                            ExecutionOutcome::Skipped,
                        );
                        return;
                    }
                };
                if active_sequences
                    .iter()
                    .any(|active| active == sequence_name)
                {
                    report.push(
                        format!("sequence.{sequence_name}"),
                        sequence_path,
                        ExecutionOutcome::Skipped,
                    );
                    return;
                }

                active_sequences.push(sequence_name.to_owned());
                let mut nested_path = sequence_path.to_vec();
                nested_path.push(sequence_name.to_owned());
                if sequence.callables.is_empty() {
                    report.push(
                        format!("sequence.{sequence_name}"),
                        sequence_path,
                        ExecutionOutcome::Skipped,
                    );
                } else {
                    for nested in &sequence.callables {
                        self.mark_skipped(nested, &nested_path, active_sequences, report);
                    }
                }
                active_sequences.pop();
            }
        }
    }

    fn resolve_component(&self, identifier: &str) -> Result<&Component, String> {
        self.resolve_components(&[identifier.to_owned()])?
            .into_iter()
            .next()
            .ok_or_else(|| format!("Component '{identifier}' does not exist"))
    }

    fn validate_sequence(
        &self,
        sequence_name: &str,
        active_sequences: &mut Vec<String>,
    ) -> Result<(), String> {
        let (sequence_name, sequence) = self.resolve_sequence(sequence_name)?;
        if let Some(position) = active_sequences
            .iter()
            .position(|active| active == sequence_name)
        {
            let mut cycle = active_sequences[position..].to_vec();
            cycle.push(sequence_name.to_owned());
            return Err(format!("Sequence cycle detected: {}", cycle.join(" -> ")));
        }

        active_sequences.push(sequence_name.to_owned());
        let result = (|| {
            for callable in &sequence.callables {
                match callable {
                    Callable::Sequence(nested) => {
                        self.validate_sequence(nested, active_sequences)?;
                    }
                    Callable::Component { component, command } => {
                        let component = self.resolve_component(component)?;
                        let template_vars = self.template_vars();
                        let mut input_resolver = InputResolver::for_validation();
                        let expanded = self.prepare_component_command(
                            component,
                            command,
                            &template_vars,
                            &mut input_resolver,
                        )?;
                        self.validate_program_checks(
                            component,
                            &expanded.programs,
                            &template_vars,
                        )?;
                    }
                }
            }
            Ok(())
        })();
        active_sequences.pop();
        result
    }
}

#[derive(Debug, Clone)]
pub struct StackLoader {
    path: Option<PathBuf>,
    directory: PathBuf,
    selected_overlays: Vec<String>,
    autodetect_overlays: bool,
}

impl Default for StackLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl StackLoader {
    pub fn new() -> Self {
        Self {
            path: None,
            directory: PathBuf::from("."),
            selected_overlays: Vec::new(),
            autodetect_overlays: true,
        }
    }

    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self {
            path: Some(path.into()),
            directory: PathBuf::from("."),
            selected_overlays: Vec::new(),
            autodetect_overlays: true,
        }
    }

    pub fn in_directory(directory: impl Into<PathBuf>) -> Self {
        Self {
            path: None,
            directory: directory.into(),
            selected_overlays: Vec::new(),
            autodetect_overlays: true,
        }
    }

    pub fn for_format(format: StackFormat) -> Self {
        Self::at(format.file_name())
    }

    pub fn with_overlays(mut self, overlays: Vec<String>) -> Self {
        self.selected_overlays = overlays;
        self
    }

    pub fn with_overlay_autodetect(mut self, enabled: bool) -> Self {
        self.autodetect_overlays = enabled;
        self
    }

    pub fn has_selected_overlays(&self) -> bool {
        !self.selected_overlays.is_empty()
    }

    pub fn path(&self) -> Result<PathBuf, String> {
        if let Some(path) = &self.path {
            return Self::absolute(path);
        }

        let directory = Self::absolute(&self.directory)?;
        let matches: Vec<PathBuf> = STACK_FILE_NAMES
            .iter()
            .map(|file_name| directory.join(file_name))
            .filter(|path| path.is_file())
            .collect();

        match matches.as_slice() {
            [] => Ok(directory.join(STACK_FILE_NAME)),
            [path] => Ok(path.clone()),
            _ => Err(format!(
                "Multiple stack files found: {}. Keep only one of {}",
                matches
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
                STACK_FILE_NAMES.join(", ")
            )),
        }
    }

    pub fn load(&self) -> Result<Stack, String> {
        Ok(self.load_with_metadata()?.stack)
    }

    pub fn load_with_metadata(&self) -> Result<LoadedStack, String> {
        let stack_path = self.path()?;
        let mut stack = self.load_base()?;

        let applied_overlays: Vec<AppliedOverlay> =
            if self.selected_overlays.is_empty() && self.autodetect_overlays {
                stack
                    .autodetect_overlay()?
                    .into_iter()
                    .map(|name| AppliedOverlay {
                        name,
                        source: OverlaySource::Autodetected,
                    })
                    .collect()
            } else {
                self.selected_overlays
                    .iter()
                    .cloned()
                    .map(|name| AppliedOverlay {
                        name,
                        source: OverlaySource::Explicit,
                    })
                    .collect()
            };

        if !stack.config.overlays.allow_multiple && applied_overlays.len() > 1 {
            return Err(format!(
                "This stack allows only one overlay, but {} were selected: {}",
                applied_overlays.len(),
                applied_overlays
                    .iter()
                    .map(|overlay| overlay.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }

        for applied_overlay in &applied_overlays {
            let overlay_name = &applied_overlay.name;
            let overlay_path = stack.resolved_overlay_path(overlay_name)?;
            let contents = fs::read_to_string(&overlay_path).map_err(|error| {
                format!(
                    "could not read overlay '{overlay_name}' from {}: {error}",
                    overlay_path.display()
                )
            })?;
            let overlay: StackOverlay = match StackFormat::from_path(&overlay_path)? {
                StackFormat::Json => serde_json::from_str(&contents).map_err(|error| {
                    format!(
                        "An error occurred loading overlay '{overlay_name}' from {}: {error}",
                        overlay_path.display()
                    )
                }),
                StackFormat::Yaml => serde_yaml_ng::from_str(&contents).map_err(|error| {
                    format!(
                        "An error occurred loading overlay '{overlay_name}' from {}: {error}",
                        overlay_path.display()
                    )
                }),
            }?;
            overlay.apply(&mut stack);
        }

        Ok(LoadedStack {
            stack,
            stack_path,
            applied_overlays,
        })
    }

    fn load_base(&self) -> Result<Stack, String> {
        let path = self.path()?;
        let contents = fs::read_to_string(&path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;

        let mut stack: Stack = match StackFormat::from_path(&path)? {
            StackFormat::Json => serde_json::from_str(&contents)
                .map_err(|error| format!("An error occurred loading the stack file: {error}")),
            StackFormat::Yaml => serde_yaml_ng::from_str(&contents)
                .map_err(|error| format!("An error occurred loading the stack file: {error}")),
        }?;
        stack.stack_directory = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        Ok(stack)
    }

    pub fn save(&self, stack: &Stack) -> Result<(), String> {
        if self.has_selected_overlays() {
            return Err("Cannot modify the base stack while overlays are applied".to_owned());
        }
        if self.autodetect_overlays
            && stack
                .config
                .overlays
                .autodetect
                .as_ref()
                .is_some_and(|settings| settings.enabled)
        {
            return Err(
                "Cannot modify the base stack while overlay autodetection is enabled".to_owned(),
            );
        }
        let path = self.path()?;
        fs::write(&path, Self::serialize(&path, stack)?)
            .map_err(|error| format!("could not write {}: {error}", path.display()))
    }

    pub fn initialize(&self) -> Result<PathBuf, String> {
        let path = self.path()?;
        let stack = Stack {
            config: StackSettings::default(),
            vars: IndexMap::new(),
            inputs: IndexMap::new(),
            overlays: IndexMap::new(),
            paths: IndexMap::new(),
            programs: IndexMap::new(),
            components: Vec::new(),
            sequences: IndexMap::new(),
            stack_directory: PathBuf::new(),
        };
        let contents = Self::serialize(&path, &stack)?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    format!("{} already exists", path.display())
                } else {
                    format!("could not create {}: {error}", path.display())
                }
            })?;
        file.write_all(contents.as_bytes())
            .map_err(|error| format!("could not write {}: {error}", path.display()))?;
        Ok(path)
    }

    pub fn complete_component_names(current: &std::ffi::OsStr) -> Vec<CompletionCandidate> {
        let Ok(stack) = Self::new().with_overlay_autodetect(false).load() else {
            return Vec::new();
        };

        stack
            .component_name_candidates(current)
            .into_iter()
            .map(CompletionCandidate::new)
            .collect()
    }

    pub fn complete_sequence_names(current: &std::ffi::OsStr) -> Vec<CompletionCandidate> {
        let Ok(stack) = Self::new().with_overlay_autodetect(false).load() else {
            return Vec::new();
        };

        stack
            .sequence_name_candidates(current)
            .into_iter()
            .map(CompletionCandidate::new)
            .collect()
    }

    fn serialize(path: &Path, stack: &Stack) -> Result<String, String> {
        match StackFormat::from_path(path)? {
            StackFormat::Json => {
                let mut contents = serde_json::to_string_pretty(stack)
                    .map_err(|error| format!("could not serialize {}: {error}", path.display()))?;
                contents.push('\n');
                Ok(contents)
            }
            StackFormat::Yaml => serde_yaml_ng::to_string(stack)
                .map_err(|error| format!("could not serialize {}: {error}", path.display())),
        }
    }

    fn absolute(path: &Path) -> Result<PathBuf, String> {
        if path.is_absolute() {
            Ok(path.to_owned())
        } else {
            let directory = env::current_dir()
                .map_err(|error| format!("could not determine the current directory: {error}"))?;
            if path == Path::new(".") {
                Ok(directory)
            } else {
                Ok(directory.join(path))
            }
        }
    }
}
