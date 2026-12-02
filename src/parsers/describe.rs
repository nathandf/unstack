use clap::{Parser, Subcommand};
use clap_complete::ArgValueCompleter;

use crate::stack::StackLoader;

#[derive(Debug, Parser)]
#[command(
    name = "unstack describe",
    about = "Show a component or sequence description"
)]
pub struct DescribeCli {
    #[command(subcommand)]
    pub command: DescribeCommand,

    #[arg(skip)]
    stack_loader: StackLoader,
}

impl DescribeCli {
    pub(crate) fn with_stack_loader(mut self, stack_loader: StackLoader) -> Self {
        self.stack_loader = stack_loader;
        self
    }

    pub fn run(&self) -> Result<(), String> {
        let stack = self.stack_loader.load()?;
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
                let sequence_value = stack
                    .sequences
                    .get(sequence)
                    .ok_or_else(|| format!("Sequence '{sequence}' does not exist"))?;
                Self::show("sequence", sequence, sequence_value.description.as_deref());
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
        /// Sequence name
        #[arg(add = ArgValueCompleter::new(StackLoader::complete_sequence_names))]
        sequence: String,
    },
}
