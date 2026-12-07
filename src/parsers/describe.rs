use clap::{Parser, Subcommand};
use clap_complete::ArgValueCompleter;

use crate::{
    runtime::{RuntimeState, StackLoadMode},
    stack::StackLoader,
};

#[derive(Debug, Parser)]
#[command(
    name = "unstack describe",
    about = "Show a component or sequence description"
)]
pub struct DescribeCli {
    #[command(subcommand)]
    pub command: DescribeCommand,
}

impl DescribeCli {
    pub fn run(&self, runtime: &mut RuntimeState) -> Result<(), String> {
        runtime.ensure_stack_loaded(StackLoadMode::Effective)?;
        let stack = runtime.stack()?;
        match &self.command {
            DescribeCommand::Component { component } => {
                let requested = [component.clone()];
                let component = stack
                    .resolve_components(&requested)?
                    .into_iter()
                    .next()
                    .ok_or_else(|| "The requested component could not be resolved".to_owned())?;
                Self::show(
                    "component",
                    &component.name,
                    component.description.as_deref(),
                );
            }
            DescribeCommand::Sequence { sequence } => {
                let (name, sequence_value) = stack.resolve_sequence(sequence)?;
                Self::show("sequence", name, sequence_value.description.as_deref());
            }
        }
        Ok(())
    }

    fn show(kind: &str, name: &str, description: Option<&str>) {
        match description.filter(|description| !description.trim().is_empty()) {
            Some(description) => println!("{description}"),
            None => eprintln!("⚠️  No description provided for {kind} '{name}'"),
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum DescribeCommand {
    /// Show a component description
    Component {
        /// Component name or alias
        #[arg(add = ArgValueCompleter::new(StackLoader::complete_component_names))]
        component: String,
    },

    /// Show a sequence description
    Sequence {
        /// Sequence name or alias
        #[arg(add = ArgValueCompleter::new(StackLoader::complete_sequence_names))]
        sequence: String,
    },
}
