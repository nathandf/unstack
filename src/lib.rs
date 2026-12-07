pub mod component;
pub mod confirmation;
pub mod input;
pub mod overlay;
pub mod parsers;
pub mod program;
pub mod runtime;
pub mod sequence;
pub mod settings;
pub mod stack;

use std::{env, ffi::OsString};

use clap::{Arg, ArgAction, CommandFactory, Parser};
use clap_complete::CompleteEnv;

pub use component::{Component, ComponentCommand, DetailedCommand};
pub use confirmation::Confirmation;
pub use input::{InputDefinition, InputOptions};
pub use overlay::Overlay;
pub use parsers::{
    components::{ComponentsCli, ComponentsCommand},
    describe::{DescribeCli, DescribeCommand},
    init::InitCli,
    life_cycle::LifecycleCli,
    overlays::{OverlaysCli, OverlaysCommand},
    run::RunCli,
};
pub use program::Program;
pub use runtime::{AppliedOverlay, LoadedStack, OverlaySource, RuntimeState, StackLoadMode};
pub use sequence::{
    Callable, ExecutionOutcome, ExecutionReport, ExecutionResult, RunOptions, Sequence,
};
pub use settings::{OverlayAutodetect, OverlaySettings, StackSettings};
pub use stack::{
    STACK_FILE_NAME, STACK_FILE_NAMES, STACK_YAML_FILE_NAME, STACK_YML_FILE_NAME, Stack,
    StackFormat, StackLoader,
};

pub struct Unstack;

impl Unstack {
    pub fn run() -> Result<(), String> {
        CompleteEnv::with_factory(Self::completion_command).complete();

        let (overlays, args) = Self::extract_overlays(env::args_os().collect())?;
        let has_selected_overlays = !overlays.is_empty();
        let stack_loader = StackLoader::new().with_overlays(overlays);
        let mut runtime = RuntimeState::new(stack_loader)?;
        match args.get(1).and_then(|argument| argument.to_str()) {
            Some("components") => {
                let components_args = std::iter::once(OsString::from("unstack components"))
                    .chain(args.into_iter().skip(2));

                ComponentsCli::try_parse_from(components_args)
                    .unwrap_or_else(|error| error.exit())
                    .run(&mut runtime)
            }
            Some("init") => {
                if has_selected_overlays {
                    return Err("Overlays cannot be applied to unstack init".to_owned());
                }
                let init_args =
                    std::iter::once(OsString::from("unstack init")).chain(args.into_iter().skip(2));

                InitCli::try_parse_from(init_args)
                    .unwrap_or_else(|error| error.exit())
                    .run(&mut runtime)
            }
            Some("describe") => {
                let describe_args = std::iter::once(OsString::from("unstack describe"))
                    .chain(args.into_iter().skip(2));

                DescribeCli::try_parse_from(describe_args)
                    .unwrap_or_else(|error| error.exit())
                    .run(&mut runtime)
            }
            Some("run") => {
                let run_args =
                    std::iter::once(OsString::from("unstack run")).chain(args.into_iter().skip(2));

                RunCli::try_parse_from(run_args)
                    .unwrap_or_else(|error| error.exit())
                    .run(&mut runtime)
            }
            Some("overlays") => {
                let overlays_args = std::iter::once(OsString::from("unstack overlays"))
                    .chain(args.into_iter().skip(2));

                OverlaysCli::try_parse_from(overlays_args)
                    .unwrap_or_else(|error| error.exit())
                    .run(&mut runtime)
            }
            _ => LifecycleCli::try_parse_from(args)
                .unwrap_or_else(|error| error.exit())
                .run(&mut runtime),
        }
    }

    fn extract_overlays(args: Vec<OsString>) -> Result<(Vec<String>, Vec<OsString>), String> {
        let mut arguments = args.into_iter();
        let executable = arguments
            .next()
            .unwrap_or_else(|| OsString::from("unstack"));
        let mut remaining = vec![executable];
        let mut overlays = Vec::new();
        let mut passthrough = false;

        while let Some(argument) = arguments.next() {
            if passthrough {
                remaining.push(argument);
                continue;
            }
            let Some(value) = argument.to_str() else {
                remaining.push(argument);
                continue;
            };
            if value == "--" {
                passthrough = true;
                remaining.push(argument);
            } else if value == "--overlay" || value == "-O" {
                let overlay = arguments
                    .next()
                    .ok_or_else(|| format!("{value} requires an overlay name"))?;
                let overlay = overlay
                    .into_string()
                    .map_err(|_| "Overlay names must be valid UTF-8".to_owned())?;
                if overlay.trim().is_empty() {
                    return Err("Overlay names must not be empty".to_owned());
                }
                overlays.push(overlay);
            } else if let Some(overlay) = value.strip_prefix("--overlay=") {
                if overlay.trim().is_empty() {
                    return Err("Overlay names must not be empty".to_owned());
                }
                overlays.push(overlay.to_owned());
            } else if let Some(overlay) = value.strip_prefix("-O").filter(|name| !name.is_empty()) {
                overlays.push(overlay.to_owned());
            } else {
                remaining.push(argument);
            }
        }

        Ok((overlays, remaining))
    }

    pub fn completion_command() -> clap::Command {
        clap::Command::new("unstack")
            .arg(
                Arg::new("overlay")
                    .short('O')
                    .long("overlay")
                    .value_name("NAME")
                    .help("Apply a named overlay; may be supplied multiple times")
                    .action(ArgAction::Append)
                    .global(true),
            )
            .subcommand(InitCli::command().name("init"))
            .subcommand(ComponentsCli::command().name("components"))
            .subcommand(DescribeCli::command().name("describe"))
            .subcommand(OverlaysCli::command().name("overlays"))
            .subcommand(RunCli::command().name("run"))
            .allow_external_subcommands(true)
    }
}
