use clap::Parser;

use crate::{
    input::InputOptions,
    runtime::{RuntimeState, StackLoadMode},
    sequence::{Callable, RunOptions},
};

#[derive(Debug, Parser)]
#[command(
    name = "unstack run",
    about = "Run configured sequences and component commands in order"
)]
pub struct RunCli {
    /// Sequence name or qualified sequence/component callable
    #[arg(required = true, value_name = "CALLABLE")]
    pub callables: Vec<Callable>,

    /// Shows each expanded command before running it
    #[arg(short, long)]
    pub verbose: bool,

    /// Shows each expanded command without running it
    #[arg(short = 'd', long)]
    pub dry_run: bool,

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
}

impl RunCli {
    pub fn run(&self, runtime: &mut RuntimeState) -> Result<(), String> {
        runtime.ensure_stack_loaded(StackLoadMode::Effective)?;
        if self.verbose {
            runtime.print_runtime_context()?;
        }
        let input_options = InputOptions::from_cli(self.interactive, &self.input_args)?;
        let report = runtime.stack()?.execute_callables_with_inputs(
            &self.callables,
            RunOptions {
                verbose: self.verbose,
                dry_run: self.dry_run,
            },
            input_options,
        );
        println!("\n{}", report.render());
        if report.has_failures() {
            Err("One or more callables failed".to_owned())
        } else {
            Ok(())
        }
    }
}
