use clap::{Parser, Subcommand};

use crate::runtime::{RuntimeState, StackLoadMode};

#[derive(Debug, Parser)]
#[command(
    name = "unstack overlays",
    about = "Inspect and manage configured overlays"
)]
pub struct OverlaysCli {
    #[command(subcommand)]
    pub command: OverlaysCommand,
}

impl OverlaysCli {
    pub fn run(&self, runtime: &mut RuntimeState) -> Result<(), String> {
        runtime.ensure_stack_loaded(StackLoadMode::Base)?;
        match self.command {
            OverlaysCommand::Detect => {
                for overlay in runtime.stack()?.detect_overlays()? {
                    println!("{overlay}");
                }
                Ok(())
            }
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum OverlaysCommand {
    /// Print every overlay whose autodetect checks pass
    Detect,
}
