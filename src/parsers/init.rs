use clap::Parser;

use crate::{runtime::RuntimeState, stack::StackFormat};

#[derive(Debug, Parser)]
#[command(
    name = "unstack init",
    about = "Create a new stack file in the current directory"
)]
pub struct InitCli {
    /// Format of the stack file to create
    #[arg(long, value_enum, default_value_t = StackFormat::Json)]
    pub format: StackFormat,
}

impl InitCli {
    pub fn run(self, runtime: &mut RuntimeState) -> Result<(), String> {
        let path = runtime.initialize_stack(self.format)?;
        println!("✅ Created {}", path.display());
        Ok(())
    }
}
