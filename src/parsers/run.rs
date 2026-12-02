use clap::Parser;

use crate::{
    sequence::{Callable, RunOptions},
    stack::StackLoader,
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

    #[arg(skip)]
    stack_loader: StackLoader,
}

impl RunCli {
    pub(crate) fn with_stack_loader(mut self, stack_loader: StackLoader) -> Self {
        self.stack_loader = stack_loader;
        self
    }

    pub fn run(&self) -> Result<(), String> {
        let report = self.stack_loader.load()?.execute_callables(
            &self.callables,
            RunOptions {
                verbose: self.verbose,
                dry_run: self.dry_run,
            },
        );
        println!("\n{}", report.render());
        if report.has_failures() {
            Err("One or more callables failed".to_owned())
        } else {
            Ok(())
        }
    }
}
