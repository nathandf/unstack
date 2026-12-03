use std::{
    collections::HashSet,
    io::{self, Write},
};

use clap::{CommandFactory, Parser, error::ErrorKind};

use crate::{component::Component, input::InputOptions, stack::StackLoader};

#[derive(Debug, Parser)]
#[command(
    name = "unstack",
    about = "Run commands from a stack file directly against one or more components",
    after_help = "Global options:\n  -O, --overlay <NAME>  Apply a named overlay; may be supplied multiple times\n\nManagement commands:\n  init        Create a new stack file\n  components  Manage configured components\n  describe    Show a component or sequence description\n  run         Run sequences and component commands\n\nRun 'unstack <management-command> --help' for more information."
)]
pub struct LifecycleCli {
    /// The command to run over the selected components
    pub command: String,

    /// The name or alias of one or more components upon which to run the command
    pub components: Vec<String>,

    /// Replaces all instances of the provided key in a command with the provided value
    #[arg(
        short = 't',
        long = "template-vars",
        value_names = ["key", "value"],
        num_args = 2,
        action = clap::ArgAction::Append
    )]
    pub template_vars: Vec<String>,

    /// Provides a value for a global or command input; may be supplied multiple times
    #[arg(
        long = "arg",
        value_names = ["KEY", "VALUE"],
        num_args = 2,
        action = clap::ArgAction::Append
    )]
    pub input_args: Vec<String>,

    /// Prompts for input values that were not provided with --arg
    #[arg(long)]
    pub interactive: bool,

    /// Selects only the components that have all the provided labels
    #[arg(short = 'l', long = "labels", num_args = 1..)]
    pub labels: Vec<String>,

    /// Shows the command to run before running it
    #[arg(short, long)]
    pub verbose: bool,

    /// Echos all the commands that would be run during normal operation
    #[arg(short, long, conflicts_with = "prompt")]
    pub dry_run: bool,

    /// Prompts for confirmation before running the command for each component
    #[arg(short, long, conflicts_with = "dry_run")]
    pub prompt: bool,

    /// Arguments that will be added to the end of the command
    #[arg(short, long, num_args = 1..)]
    pub args: Vec<String>,

    #[arg(skip)]
    stack_loader: StackLoader,
}

impl LifecycleCli {
    pub(crate) fn with_stack_loader(mut self, stack_loader: StackLoader) -> Self {
        self.stack_loader = stack_loader;
        self
    }

    pub fn run(self) -> Result<(), String> {
        let stack = self.stack_loader.load()?;

        if stack.components.is_empty() {
            return Err(
                "Invalid stack file. The components property must be a non-empty array of component objects".to_owned(),
            );
        }

        if self.components.is_empty() && self.labels.is_empty() {
            Self::cli_error("provide one or more components or --labels");
        }

        let mut components = stack.resolve_components(&self.components)?;
        if !self.labels.is_empty() {
            components.retain(|component| {
                self.labels
                    .iter()
                    .all(|requested| component.labels.contains(requested))
            });
        }

        let mut template_vars = stack.template_vars();
        let mut checked_programs = HashSet::new();
        for pair in self.template_vars.chunks_exact(2) {
            if let Some((_, value)) = template_vars.iter_mut().find(|(key, _)| key == &pair[0]) {
                *value = pair[1].clone();
            } else {
                template_vars.push((pair[0].clone(), pair[1].clone()));
            }
        }
        let input_options = InputOptions::from_cli(self.interactive, &self.input_args)?;
        let mut input_resolver = stack.input_resolver(input_options)?;

        for component in components {
            let component_name = component.name()?;
            if !component.commands.contains_key(&self.command) {
                eprintln!(
                    "⚠️  Command '{}' does not exist for component '{}'",
                    self.command, component_name
                );
                continue;
            }

            let expanded = stack.prepare_component_command(
                component,
                &self.command,
                &template_vars,
                &mut input_resolver,
            )?;
            let mut command = expanded.command;
            for argument in &self.args {
                command.push(' ');
                command.push_str(argument);
            }

            if self.dry_run {
                if self.verbose {
                    println!("🧪 Would run: `{command}`");
                }
                continue;
            }

            let command_to_run = format!("set -e; {command}");
            let confirmed = !self.prompt
                || Self::prompt(
                    &format!("Confirm to run the following command: {command_to_run}"),
                    &["y"],
                    &["n"],
                )?;

            if confirmed {
                stack.run_program_checks(
                    component,
                    &expanded.programs,
                    &template_vars,
                    &mut checked_programs,
                    self.verbose,
                )?;
                if self.verbose {
                    println!("🚀 Running: `{command}`");
                }
                Component::execute_shell(&command)?;
            }
        }

        Ok(())
    }

    fn prompt(message: &str, affirmations: &[&str], negations: &[&str]) -> Result<bool, String> {
        if affirmations.is_empty() || negations.is_empty() {
            return Err("Affirmations and negations must each have at least one item".to_owned());
        }

        let valid_options: Vec<&str> = affirmations
            .iter()
            .chain(negations.iter())
            .copied()
            .collect();
        loop {
            print!("{message}\n{valid_options:?}: ");
            io::stdout()
                .flush()
                .map_err(|error| format!("failed to display prompt: {error}"))?;

            let mut response = String::new();
            io::stdin()
                .read_line(&mut response)
                .map_err(|error| format!("failed to read prompt response: {error}"))?;
            let response = response.trim_end_matches(['\r', '\n']);

            if affirmations.contains(&response) {
                return Ok(true);
            }
            if negations.contains(&response) {
                return Ok(false);
            }
            println!("Invalid option. Must provide one of the following: {valid_options:?}");
        }
    }

    fn cli_error(message: &str) -> ! {
        Self::command()
            .error(ErrorKind::ArgumentConflict, message)
            .exit()
    }
}
