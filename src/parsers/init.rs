use clap::Parser;

use crate::stack::{StackFormat, StackLoader};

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
    pub fn run(self) -> Result<(), String> {
        let existing = StackLoader::new().path()?;
        if existing.exists() {
            return Err(format!("{} already exists", existing.display()));
        }
        let path = StackLoader::for_format(self.format).initialize()?;
        println!("✅ Created {}", path.display());
        Ok(())
    }
}
