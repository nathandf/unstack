use std::collections::HashSet;

use clap::{CommandFactory, Parser, error::ErrorKind};

use crate::{
    component::Component,
    confirmation::Confirmation,
    input::InputOptions,
    runtime::{RuntimeState, StackLoadMode},
};

#[derive(Debug, Parser)]
#[command(
    name = "unstack",
    about = "Run commands from a stack file directly against one or more components",
    after_help = "Global options:\n  -O, --overlay <NAME>  Apply a named overlay; may be supplied multiple times\n\nManagement commands:\n  init        Create a new stack file\n  components  Manage configured components\n  describe    Show a component or sequence description\n  overlays    Inspect and manage configured overlays\n  run         Run sequences and component commands\n\nRun 'unstack <management-command> --help' for more information."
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
}

impl LifecycleCli {
    pub fn run(self, runtime: &mut RuntimeState) -> Result<(), String> {
        runtime.ensure_stack_loaded(StackLoadMode::Effective)?;
        if self.verbose {
            runtime.print_runtime_context()?;
        }
        let stack = runtime.stack()?;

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

            let cli_confirmation = Confirmation::default();
            let confirmation = expanded
                .confirmation
                .as_ref()
                .or(self.prompt.then_some(&cli_confirmation));
            let confirmed = match confirmation {
                Some(confirmation) => {
                    confirmation.prompt("command", &format!("{component_name}.{}", self.command))?
                }
                None => true,
            };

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

    fn cli_error(message: &str) -> ! {
        Self::command()
            .error(ErrorKind::ArgumentConflict, message)
            .exit()
    }
}
