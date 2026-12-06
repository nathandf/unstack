use std::{collections::HashSet, path::PathBuf};

use clap::{Parser, Subcommand, ValueHint};
use clap_complete::ArgValueCompleter;
use dialoguer::Select;

use crate::{
    component::Component,
    input::InputOptions,
    stack::{Stack, StackLoader},
};

#[derive(Debug, Parser)]
#[command(
    name = "unstack components",
    about = "Manage components defined in a stack file"
)]
pub struct ComponentsCli {
    #[command(subcommand)]
    pub command: Option<ComponentsCommand>,

    /// Provides a value for an input used by an interactively selected command
    #[arg(
        long = "arg",
        value_names = ["KEY", "VALUE"],
        num_args = 2,
        action = clap::ArgAction::Append,
        global = true
    )]
    pub input_args: Vec<String>,

    /// Prompts for missing input values on an interactively selected command
    #[arg(long, global = true)]
    pub interactive: bool,

    #[arg(skip)]
    stack_loader: StackLoader,
}

impl ComponentsCli {
    pub(crate) fn with_stack_loader(mut self, stack_loader: StackLoader) -> Self {
        self.stack_loader = stack_loader;
        self
    }

    pub fn run(self) -> Result<(), String> {
        let Self {
            command,
            input_args,
            interactive,
            stack_loader,
        } = self;
        if stack_loader.has_selected_overlays()
            && matches!(
                &command,
                Some(ComponentsCommand::Register { .. } | ComponentsCommand::Unregister { .. })
            )
        {
            return Err("Cannot modify the base stack while overlays are applied".to_owned());
        }
        let stack_loader = if matches!(
            &command,
            Some(ComponentsCommand::Register { .. } | ComponentsCommand::Unregister { .. })
        ) {
            stack_loader.with_overlay_autodetect(false)
        } else {
            stack_loader
        };
        let mut stack = stack_loader.load()?;

        match command {
            None => {
                Self::run_interactive(&stack, InputOptions::from_cli(interactive, &input_args)?)
            }
            Some(ComponentsCommand::List) => {
                stack.validate_component_identifiers()?;
                for component in &stack.components {
                    if component.aliases.is_empty() {
                        println!("{}", component.name);
                    } else {
                        println!(
                            "{} (aliases: {})",
                            component.name,
                            component.aliases.join(", ")
                        );
                    }
                }
                Ok(())
            }
            Some(ComponentsCommand::Details { component }) => {
                stack.validate_component_identifiers()?;
                let requested = [component];
                let component = stack
                    .resolve_components(&requested)?
                    .into_iter()
                    .next()
                    .ok_or_else(|| "The requested component could not be resolved".to_owned())?;
                println!("{}", component.format_details());
                Ok(())
            }
            Some(ComponentsCommand::Register {
                path,
                name,
                aliases,
            }) => {
                if !path.is_dir() {
                    return Err(format!(
                        "Component directory '{}' does not exist or is not a directory",
                        path.display()
                    ));
                }
                let name = match name {
                    Some(name) => name,
                    None => Component::name_from_path(&path)?,
                };

                let component = Component::registered(
                    name.clone(),
                    path.to_string_lossy().into_owned(),
                    aliases,
                );
                stack.register(component)?;
                stack_loader.save(&stack)?;
                println!("✅ Registered component '{name}' from {}", path.display());
                Ok(())
            }
            Some(ComponentsCommand::Unregister { component, path }) => {
                let (value, by_path) = match (component, path) {
                    (Some(component), None) => (component, false),
                    (None, Some(path)) => (path.to_string_lossy().into_owned(), true),
                    _ => unreachable!("clap requires exactly one unregister target"),
                };
                let removed = stack.unregister(&value, by_path)?;
                stack_loader.save(&stack)?;
                println!("✅ Unregistered component '{}'", removed.name);
                Ok(())
            }
            Some(ComponentsCommand::Validate) => {
                stack.validate()?;
                println!("✅ {} is valid", stack_loader.path()?.display());
                Ok(())
            }
        }
    }

    fn run_interactive(stack: &Stack, input_options: InputOptions) -> Result<(), String> {
        stack.validate_component_identifiers()?;

        let component_names: Vec<&str> = stack
            .components
            .iter()
            .map(Component::name)
            .collect::<Result<_, _>>()?;
        let component_index = Select::new()
            .with_prompt("Select a component")
            .items(&component_names)
            .default(0)
            .interact()
            .map_err(|error| format!("could not select a component: {error}"))?;
        let component = &stack.components[component_index];

        if component.commands.is_empty() {
            return Err(format!(
                "Component '{}' does not define any commands",
                component.name
            ));
        }

        let command_names: Vec<&str> = component.commands.keys().map(String::as_str).collect();
        let command_index = Select::new()
            .with_prompt(format!("Select a command for {}", component.name))
            .items(&command_names)
            .default(0)
            .interact()
            .map_err(|error| format!("could not select a command: {error}"))?;
        let command_name = command_names[command_index];

        let template_vars = stack.template_vars();
        let mut input_resolver = stack.input_resolver(input_options)?;
        let expanded = stack.prepare_component_command(
            component,
            command_name,
            &template_vars,
            &mut input_resolver,
        )?;
        stack.run_program_checks(
            component,
            &expanded.programs,
            &template_vars,
            &mut HashSet::new(),
            false,
        )?;
        println!("🚀 Running: `{}`", expanded.command);
        Component::execute_shell(&expanded.command)
    }
}

#[derive(Debug, Subcommand)]
pub enum ComponentsCommand {
    /// List configured components
    List,

    /// Show the details of a configured component
    Details {
        /// Component name or alias
        component: String,
    },

    /// Register a directory as a component
    Register {
        /// Directory containing the component
        #[arg(value_hint = ValueHint::DirPath)]
        path: PathBuf,

        /// Component name; defaults to the directory name
        name: Option<String>,

        /// Alias for the component; may be supplied multiple times
        #[arg(short = 'a', long = "alias")]
        aliases: Vec<String>,
    },

    /// Remove a registered component
    Unregister {
        /// Component name
        #[arg(
            required_unless_present = "path",
            conflicts_with = "path",
            add = ArgValueCompleter::new(StackLoader::complete_component_names)
        )]
        component: Option<String>,

        /// Match the component using its rootDir
        #[arg(
            short = 'p',
            long = "path",
            value_hint = ValueHint::DirPath,
            required_unless_present = "component",
            conflicts_with = "component"
        )]
        path: Option<PathBuf>,
    },

    /// Validate components and their commands
    Validate,
}
