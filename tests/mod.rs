use std::env;

use clap::{CommandFactory, Parser, ValueHint};
use serde_json::json;
use unstack::*;

#[test]
fn parses_the_cli_shape() {
    let cli = LifecycleCli::try_parse_from([
        "unstack",
        "deploy",
        "api",
        "web",
        "-t",
        "environment",
        "prod",
        "-v",
        "-a",
        "force",
    ])
    .unwrap();

    assert_eq!(cli.command, "deploy");
    assert_eq!(cli.components, ["api", "web"]);
    assert_eq!(cli.template_vars, ["environment", "prod"]);
    assert_eq!(cli.args, ["force"]);
    assert!(cli.verbose);
}

#[test]
fn parses_noninteractive_and_interactive_input_options() {
    let lifecycle = LifecycleCli::try_parse_from([
        "unstack",
        "deploy",
        "api",
        "--arg",
        "environment",
        "production",
        "--interactive",
    ])
    .unwrap();
    assert_eq!(lifecycle.input_args, ["environment", "production"]);
    assert!(lifecycle.interactive);

    let run = RunCli::try_parse_from([
        "unstack run",
        "c.api.deploy",
        "--arg",
        "target",
        "api",
        "--interactive",
    ])
    .unwrap();
    assert_eq!(run.input_args, ["target", "api"]);
    assert!(run.interactive);
}

#[test]
fn rejects_the_all_option() {
    let error = LifecycleCli::try_parse_from(["unstack", "deploy", "--all"]).unwrap_err();
    assert_eq!(error.kind(), clap::error::ErrorKind::UnknownArgument);
}

#[test]
fn parses_run_callables_in_all_supported_forms() {
    let cli = RunCli::try_parse_from([
        "unstack run",
        "foo",
        "sequence.bar",
        "s.baz",
        "component.api.start",
        "c.web.build",
        "-v",
        "-d",
    ])
    .unwrap();

    assert_eq!(
        cli.callables,
        [
            Callable::Sequence("foo".to_owned()),
            Callable::Sequence("bar".to_owned()),
            Callable::Sequence("baz".to_owned()),
            Callable::Component {
                component: "api".to_owned(),
                command: "start".to_owned(),
            },
            Callable::Component {
                component: "web".to_owned(),
                command: "build".to_owned(),
            },
        ]
    );
    assert!(cli.verbose);
    assert!(cli.dry_run);
}

#[test]
fn rejects_invalid_run_callables() {
    let error = RunCli::try_parse_from(["unstack run", "component.api"]).unwrap_err();
    assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
}

#[test]
fn parses_describe_subcommands() {
    let component =
        DescribeCli::try_parse_from(["unstack describe", "component", "backend"]).unwrap();
    assert!(matches!(
        component.command,
        DescribeCommand::Component { component } if component == "backend"
    ));

    let sequence = DescribeCli::try_parse_from(["unstack describe", "sequence", "start"]).unwrap();
    assert!(matches!(
        sequence.command,
        DescribeCommand::Sequence { sequence } if sequence == "start"
    ));
}

#[test]
fn describe_has_its_own_help() {
    let error = DescribeCli::try_parse_from(["unstack describe", "--help"]).unwrap_err();
    let help = error.to_string();

    assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
    assert!(help.contains("Usage: unstack describe <COMMAND>"));
    assert!(help.contains("component"));
    assert!(help.contains("sequence"));
}

#[test]
fn overlays_has_its_own_detect_command() {
    let cli = OverlaysCli::try_parse_from(["unstack overlays", "detect"]).unwrap();
    assert!(matches!(cli.command, OverlaysCommand::Detect));

    let error = OverlaysCli::try_parse_from(["unstack overlays", "--help"]).unwrap_err();
    let help = error.to_string();
    assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
    assert!(help.contains("Usage: unstack overlays <COMMAND>"));
    assert!(help.contains("detect"));
}

#[test]
fn serializes_sequence_callables_as_strings() {
    let sequence: Sequence = serde_json::from_value(json!({
        "description": "Start the API and dependent services",
        "aliases": ["up"],
        "continueOnError": true,
        "callables": ["c.api.start", "s.services"]
    }))
    .unwrap();

    assert_eq!(
        sequence.callables,
        [
            Callable::Component {
                component: "api".to_owned(),
                command: "start".to_owned(),
            },
            Callable::Sequence("services".to_owned()),
        ]
    );
    assert_eq!(
        sequence.description.as_deref(),
        Some("Start the API and dependent services")
    );
    assert_eq!(sequence.aliases, ["up"]);
    assert_eq!(
        serde_json::to_value(&sequence).unwrap(),
        json!({
            "description": "Start the API and dependent services",
            "aliases": ["up"],
            "continueOnError": true,
            "callables": ["component.api.start", "sequence.services"]
        })
    );
}

#[test]
fn components_has_its_own_help() {
    let error = ComponentsCli::try_parse_from(["unstack components", "--help"]).unwrap_err();
    let help = error.to_string();

    assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
    assert!(help.contains("Usage: unstack components [OPTIONS] [COMMAND]"));
    assert!(help.contains("list"));
    assert!(help.contains("details"));
    assert!(help.contains("register"));
    assert!(help.contains("unregister"));
    assert!(help.contains("validate"));
}

#[test]
fn parses_component_details_by_identifier() {
    let cli = ComponentsCli::try_parse_from(["unstack components", "details", "backend"]).unwrap();

    assert!(matches!(
        cli.command,
        Some(ComponentsCommand::Details { component }) if component == "backend"
    ));
}

#[test]
fn components_without_a_command_starts_interactive_mode() {
    let cli = ComponentsCli::try_parse_from(["unstack components"]).unwrap();
    assert!(cli.command.is_none());
}

#[test]
fn parses_component_registration_with_repeated_aliases() {
    let cli = ComponentsCli::try_parse_from([
        "unstack components",
        "register",
        "./services/api",
        "api",
        "-a",
        "backend",
        "--alias",
        "server",
    ])
    .unwrap();

    assert!(matches!(
        cli.command,
        Some(ComponentsCommand::Register {
            path,
            name,
            aliases
        }) if path == std::path::Path::new("./services/api")
            && name.as_deref() == Some("api")
            && aliases == ["backend", "server"]
    ));
}

#[test]
fn component_registration_name_is_optional() {
    let cli = ComponentsCli::try_parse_from([
        "unstack components",
        "register",
        "./services/api",
        "--alias",
        "backend",
    ])
    .unwrap();

    assert!(matches!(
        cli.command,
        Some(ComponentsCommand::Register {
            path,
            name: None,
            aliases
        }) if path == std::path::Path::new("./services/api") && aliases == ["backend"]
    ));
    assert_eq!(
        Component::name_from_path(std::path::Path::new("./services/api")).unwrap(),
        "api"
    );
}

#[test]
fn component_registration_path_is_marked_for_directory_completion() {
    let command = ComponentsCli::command();
    let register = command
        .get_subcommands()
        .find(|command| command.get_name() == "register")
        .unwrap();
    let path = register
        .get_arguments()
        .find(|argument| argument.get_id() == "path")
        .unwrap();

    assert_eq!(path.get_value_hint(), ValueHint::DirPath);
}

#[test]
fn parses_component_unregistration_by_name_or_path() {
    let by_name =
        ComponentsCli::try_parse_from(["unstack components", "unregister", "api"]).unwrap();
    assert!(matches!(
        by_name.command,
        Some(ComponentsCommand::Unregister {
            component: Some(component),
            path: None
        }) if component == "api"
    ));

    let by_path = ComponentsCli::try_parse_from([
        "unstack components",
        "unregister",
        "--path",
        "services/api",
    ])
    .unwrap();
    assert!(matches!(
        by_path.command,
        Some(ComponentsCommand::Unregister {
            component: None,
            path: Some(path)
        }) if path == std::path::Path::new("services/api")
    ));
}

#[test]
fn unregister_path_is_marked_for_directory_completion() {
    let command = ComponentsCli::command();
    let unregister = command
        .get_subcommands()
        .find(|command| command.get_name() == "unregister")
        .unwrap();
    let path = unregister
        .get_arguments()
        .find(|argument| argument.get_id() == "path")
        .unwrap();

    assert_eq!(path.get_value_hint(), ValueHint::DirPath);
}

#[test]
fn completes_registered_component_names_by_prefix() {
    let stack: Stack = serde_json::from_value(json!({
        "components": [
            {"name": "api", "aliases": ["backend"]},
            {"name": "admin"},
            {"name": "web"}
        ],
        "sequences": {
            "assemble": {"aliases": ["build"], "callables": []},
            "deploy": {"callables": []}
        }
    }))
    .unwrap();

    assert_eq!(
        stack.component_name_candidates(std::ffi::OsStr::new("a")),
        ["api", "admin"]
    );
    assert!(
        stack
            .component_name_candidates(std::ffi::OsStr::new("z"))
            .is_empty()
    );
    assert_eq!(
        stack.sequence_name_candidates(std::ffi::OsStr::new("a")),
        ["assemble"]
    );
    assert_eq!(
        stack.sequence_name_candidates(std::ffi::OsStr::new("b")),
        ["build"]
    );
}

#[test]
fn completion_model_contains_management_commands() {
    let command = Unstack::completion_command();
    let names: Vec<_> = command
        .get_subcommands()
        .map(clap::Command::get_name)
        .collect();

    assert_eq!(names, ["init", "components", "describe", "overlays", "run"]);
}

#[test]
fn root_help_emphasizes_lifecycle_commands() {
    let error = LifecycleCli::try_parse_from(["unstack", "--help"]).unwrap_err();
    let help = error.to_string();

    assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
    assert!(help.contains("Run commands from a stack file directly"));
    assert!(help.contains("Usage: unstack [OPTIONS] <COMMAND> [COMPONENTS]..."));
    assert!(help.contains("Management commands:"));
    assert!(help.contains("init"));
    assert!(help.contains("overlays"));
    assert!(help.contains("unstack <management-command> --help"));
}

#[test]
fn parses_init_as_a_management_command() {
    let json = InitCli::try_parse_from(["unstack init"]).unwrap();
    assert_eq!(json.format, StackFormat::Json);

    let yaml = InitCli::try_parse_from(["unstack init", "--format", "yaml"]).unwrap();
    assert_eq!(yaml.format, StackFormat::Yaml);

    let error = InitCli::try_parse_from(["unstack init", "unexpected"]).unwrap_err();
    assert_eq!(error.kind(), clap::error::ErrorKind::UnknownArgument);
}

#[test]
fn loads_and_preserves_yaml_stack_files() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory =
        env::temp_dir().join(format!("unstack-yaml-test-{}-{unique}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join(STACK_YAML_FILE_NAME);
    std::fs::write(
        &path,
        r#"vars:
  environment: development
components:
  - name: api
    commands:
      start: "echo {{ vars.environment }}"
sequences:
  start:
    callables:
      - c.api.start
"#,
    )
    .unwrap();

    let loader = StackLoader::in_directory(&directory);
    assert_eq!(loader.path().unwrap(), path);
    let mut stack = loader.load().unwrap();
    assert_eq!(stack.vars["environment"], "development");
    assert_eq!(stack.sequences["start"].callables.len(), 1);
    stack.vars.insert("environment".into(), "test".into());
    loader.save(&stack).unwrap();

    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.starts_with("vars:"));
    assert!(!saved.trim_start().starts_with('{'));
    assert_eq!(loader.load().unwrap().vars["environment"], "test");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn supports_the_short_yaml_extension() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory =
        env::temp_dir().join(format!("unstack-yml-test-{}-{unique}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join(STACK_YML_FILE_NAME);
    std::fs::write(&path, "components:\n  - name: api\n").unwrap();

    let loader = StackLoader::in_directory(&directory);
    assert_eq!(loader.path().unwrap(), path);
    assert_eq!(loader.load().unwrap().components[0].name, "api");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn deserializes_named_overlays_and_resolves_their_paths() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-overlays-path-test-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let stack_path = directory.join(STACK_FILE_NAME);
    std::fs::write(
        &stack_path,
        serde_json::to_string(&json!({
            "overlays": {
                "local": {
                    "path": "custom/overlays/local.yaml",
                    "description": "Local development overrides"
                },
                "absolute": {"path": directory.join("production.yaml")}
            },
            "components": [{"name": "api"}]
        }))
        .unwrap(),
    )
    .unwrap();
    let stack = StackLoader::at(&stack_path).load().unwrap();
    assert_eq!(
        stack.overlays["local"].description.as_deref(),
        Some("Local development overrides")
    );
    assert!(stack.overlays["absolute"].description.is_none());
    assert_eq!(
        stack.resolved_overlay_path("local").unwrap(),
        directory.join("custom/overlays/local.yaml")
    );
    assert_eq!(
        stack.resolved_overlay_path("absolute").unwrap(),
        directory.join("production.yaml")
    );
    assert_eq!(
        stack.resolved_overlay_path("missing").unwrap_err(),
        "Overlay 'missing' is not defined"
    );

    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn overlay_autodetect_configuration_has_safe_defaults() {
    let defaults: OverlayAutodetect = serde_json::from_value(json!({})).unwrap();
    assert!(!defaults.enabled);
    assert!(defaults.required);

    let stack: Stack = serde_json::from_value(json!({
        "components": [{"name": "api"}]
    }))
    .unwrap();
    assert!(stack.config.overlays.autodetect.is_none());
    assert!(stack.config.overlays.allow_multiple);

    let stack: Stack = serde_json::from_value(json!({
        "config": {"overlays": {
            "allowMultiple": false,
            "autodetect": {"enabled": true}
        }},
        "overlays": {
            "local": {
                "path": "local.yaml",
                "autodetectChecks": ["true"]
            }
        },
        "components": [{"name": "api"}]
    }))
    .unwrap();
    assert!(!stack.config.overlays.allow_multiple);
    let settings = stack.config.overlays.autodetect.unwrap();
    assert!(settings.enabled);
    assert!(settings.required);
    assert_eq!(stack.overlays["local"].autodetect_checks, ["true"]);
}

#[test]
fn rejects_multiple_explicit_overlays_when_the_stack_disallows_them() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-single-overlay-test-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join(STACK_FILE_NAME),
        serde_json::to_string(&json!({
            "config": {"overlays": {"allowMultiple": false}},
            "overlays": {
                "local": {"path": "local.yaml"},
                "secrets": {"path": "secrets.yaml"}
            },
            "components": [{"name": "api"}]
        }))
        .unwrap(),
    )
    .unwrap();

    let error = StackLoader::in_directory(&directory)
        .with_overlays(vec!["local".to_owned(), "secrets".to_owned()])
        .load()
        .unwrap_err();
    assert_eq!(
        error,
        "This stack allows only one overlay, but 2 were selected: local, secrets"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn overlays_detect_prints_every_matching_overlay() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-overlays-detect-test-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("local-marker"), "").unwrap();
    std::fs::write(
        directory.join(STACK_FILE_NAME),
        serde_json::to_string(&json!({
            "config": {"overlays": {
                "allowMultiple": false,
                "autodetect": {"enabled": true, "required": true}
            }},
            "overlays": {
                "local": {
                    "path": "local.yaml",
                    "autodetectChecks": ["test -f local-marker", "true"]
                },
                "always": {
                    "path": "always.yaml",
                    "autodetectChecks": ["true"]
                },
                "miss": {
                    "path": "miss.yaml",
                    "autodetectChecks": ["true", "false"]
                },
                "manual": {"path": "manual.yaml"}
            },
            "components": [{"name": "api"}]
        }))
        .unwrap(),
    )
    .unwrap();

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_unstack"))
        .args(["overlays", "detect"])
        .current_dir(&directory)
        .output()
        .unwrap();

    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "local\nalways\n");
    assert!(output.stderr.is_empty());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn autodetects_an_overlay_from_checks_run_in_the_stack_directory() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-overlay-autodetect-test-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(directory.join("overlays")).unwrap();
    std::fs::write(directory.join("detect-local"), "").unwrap();
    std::fs::write(
        directory.join(STACK_FILE_NAME),
        serde_json::to_string(&json!({
            "config": {"overlays": {"autodetect": {"enabled": true}}},
            "overlays": {
                "local": {
                    "path": "overlays/local.yaml",
                    "autodetectChecks": ["test -f detect-local", "test ! -f missing"]
                },
                "other": {
                    "path": "overlays/other.yaml",
                    "autodetectChecks": ["false"]
                }
            },
            "components": [{
                "name": "api",
                "commands": {"start": "echo base"}
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    std::fs::write(
        directory.join("overlays/local.yaml"),
        "components:\n  - name: api\n    commands:\n      start: echo local\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("overlays/other.yaml"),
        "components:\n  - name: api\n    commands:\n      start: echo other\n",
    )
    .unwrap();

    let loader = StackLoader::in_directory(&directory);
    let detected = loader.clone().load_with_metadata().unwrap();
    assert_eq!(detected.stack.components[0].commands["start"], "echo local");
    assert_eq!(detected.stack_path, directory.join(STACK_FILE_NAME));
    assert_eq!(
        detected.applied_overlays,
        [AppliedOverlay {
            name: "local".to_owned(),
            source: OverlaySource::Autodetected,
        }]
    );

    let explicit = loader
        .with_overlays(vec!["other".to_owned()])
        .load_with_metadata()
        .unwrap();
    assert_eq!(explicit.stack.components[0].commands["start"], "echo other");
    assert_eq!(
        explicit.applied_overlays,
        [AppliedOverlay {
            name: "other".to_owned(),
            source: OverlaySource::Explicit,
        }]
    );

    let mut runtime = RuntimeState::new(StackLoader::in_directory(&directory)).unwrap();
    runtime
        .ensure_stack_loaded(StackLoadMode::Effective)
        .unwrap();
    assert_eq!(runtime.applied_overlays().unwrap()[0].name, "local");
    runtime
        .ensure_stack_loaded(StackLoadMode::Effective)
        .unwrap();
    assert!(
        runtime
            .ensure_stack_loaded(StackLoadMode::Base)
            .unwrap_err()
            .contains("already loaded in Effective mode")
    );

    let mut base_runtime = RuntimeState::new(StackLoader::in_directory(&directory)).unwrap();
    base_runtime
        .ensure_stack_loaded(StackLoadMode::Base)
        .unwrap();
    assert!(base_runtime.applied_overlays().unwrap().is_empty());
    assert_eq!(
        base_runtime.stack().unwrap().components[0].commands["start"],
        "echo base"
    );
    base_runtime
        .stack_mut()
        .unwrap()
        .register(Component::registered(
            "worker".to_owned(),
            "worker".to_owned(),
            Vec::new(),
        ))
        .unwrap();
    base_runtime.save_base_stack().unwrap();
    let saved_base = StackLoader::in_directory(&directory)
        .with_overlay_autodetect(false)
        .load()
        .unwrap();
    assert!(
        saved_base
            .components
            .iter()
            .any(|component| component.name == "worker")
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn enforces_required_and_unambiguous_overlay_autodetection() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-overlay-autodetect-errors-test-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join(STACK_FILE_NAME);
    let write_stack = |required: bool, first: &str, second: &str| {
        std::fs::write(
            &path,
            serde_json::to_string(&json!({
                "config": {"overlays": {
                    "autodetect": {"enabled": true, "required": required}
                }},
                "overlays": {
                    "first": {"path": "first.yaml", "autodetectChecks": [first]},
                    "second": {"path": "second.yaml", "autodetectChecks": [second]}
                },
                "components": [{"name": "api"}]
            }))
            .unwrap(),
        )
        .unwrap();
    };

    write_stack(true, "false", "false");
    assert_eq!(
        StackLoader::at(&path).load().unwrap_err(),
        "Overlay autodetection did not match any configured overlay"
    );

    write_stack(false, "false", "false");
    assert_eq!(StackLoader::at(&path).load().unwrap().components.len(), 1);

    write_stack(true, "true", "true");
    assert_eq!(
        StackLoader::at(&path).load().unwrap_err(),
        "Overlay autodetection matched multiple overlays: first, second. Select one explicitly with --overlay"
    );

    write_stack(true, "exit 2", "false");
    assert!(
        StackLoader::at(&path)
            .load()
            .unwrap_err()
            .contains("Autodetect check for overlay 'first' exited with status 2")
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn applies_partial_overlays_in_the_requested_order() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-overlay-merge-test-{}-{unique}",
        std::process::id()
    ));
    let overlays_directory = directory.join("unstack/overlays");
    std::fs::create_dir_all(&overlays_directory).unwrap();
    std::fs::write(
        directory.join(STACK_FILE_NAME),
        serde_json::to_string(&json!({
            "vars": {"environment": "base", "preserved": "yes"},
            "inputs": {"mode": {"choices": ["base"]}},
            "overlays": {
                "local": {"path": "unstack/overlays/local.yaml"},
                "developer": {"path": "unstack/overlays/developer.json"}
            },
            "path": {"base": "base.txt"},
            "components": [{
                "name": "api",
                "description": "Base API",
                "aliases": ["backend"],
                "rootDir": "services/api",
                "commands": {"start": "echo base", "stop": "echo stop"}
            }],
            "sequences": {"cycle": {"callables": ["c.api.stop"]}}
        }))
        .unwrap(),
    )
    .unwrap();
    std::fs::write(
        overlays_directory.join("local.yaml"),
        r#"vars:
  environment: local
inputs:
  mode:
    choices: [local]
  optional:
    nullable: true
path:
  local: local.txt
components:
  - name: api
    description: Local API
    rootDir: null
    commands:
      start: echo local
      debug: echo debug
  - name: worker
    commands:
      start: echo worker
sequences:
  cycle:
    callables:
      - c.api.start
"#,
    )
    .unwrap();
    std::fs::write(
        overlays_directory.join("developer.json"),
        serde_json::to_string(&json!({
            "vars": {"environment": "developer"},
            "inputs": {"mode": {"choices": ["developer"]}},
            "components": [{
                "name": "api",
                "commands": {"start": "echo developer"}
            }]
        }))
        .unwrap(),
    )
    .unwrap();

    let stack = StackLoader::in_directory(&directory)
        .with_overlays(vec!["local".to_owned(), "developer".to_owned()])
        .load()
        .unwrap();
    assert_eq!(stack.vars["environment"], "developer");
    assert_eq!(stack.vars["preserved"], "yes");
    assert_eq!(
        stack.inputs["mode"].choices.as_ref().unwrap(),
        &["developer"]
    );
    assert!(stack.inputs["optional"].nullable);
    assert_eq!(stack.paths["base"], "base.txt");
    assert_eq!(stack.paths["local"], "local.txt");
    assert_eq!(stack.components.len(), 2);
    let api = &stack.components[0];
    assert_eq!(api.description.as_deref(), Some("Local API"));
    assert_eq!(api.aliases, ["backend"]);
    assert!(api.root_dir.is_none());
    assert_eq!(api.commands["start"], "echo developer");
    assert_eq!(api.commands["stop"], "echo stop");
    assert_eq!(api.commands["debug"], "echo debug");
    assert_eq!(
        stack.sequences["cycle"].callables[0].to_string(),
        "component.api.start"
    );

    let error = StackLoader::in_directory(&directory)
        .with_overlays(vec!["missing".to_owned()])
        .load()
        .unwrap_err();
    assert_eq!(error, "Overlay 'missing' is not defined");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn applies_the_global_overlay_flag_to_lifecycle_commands() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-overlay-cli-test-{}-{unique}",
        std::process::id()
    ));
    let overlays_directory = directory.join("unstack/overlays");
    std::fs::create_dir_all(&overlays_directory).unwrap();
    std::fs::write(
        directory.join(STACK_FILE_NAME),
        serde_json::to_string(&json!({
            "overlays": {"local": {"path": "unstack/overlays/local.yaml"}},
            "components": [{
                "name": "api",
                "commands": {"build": "echo base"}
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    std::fs::write(
        overlays_directory.join("local.yaml"),
        "components:\n  - name: api\n    commands:\n      build: echo overlay\n",
    )
    .unwrap();

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_unstack"))
        .args([
            "build",
            "api",
            "--overlay",
            "local",
            "--dry-run",
            "--verbose",
        ])
        .current_dir(&directory)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "🔎 Using overlay: local (explicit)\n🧪 Would run: `echo overlay`\n"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn rejects_ambiguous_stack_files() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-ambiguous-stack-test-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join(STACK_FILE_NAME), "{}").unwrap();
    std::fs::write(directory.join(STACK_YAML_FILE_NAME), "{}").unwrap();

    let error = StackLoader::in_directory(&directory).path().unwrap_err();
    assert!(error.contains("Multiple stack files found"));
    assert!(error.contains(STACK_FILE_NAME));
    assert!(error.contains(STACK_YAML_FILE_NAME));
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn both_example_stack_formats_load_and_validate() {
    for path in ["examples/json/stack.json", "examples/yaml/stack.yaml"] {
        let stack = StackLoader::at(path).load().unwrap();
        stack.validate().unwrap();
        assert_eq!(stack.components.len(), 2);
        assert_eq!(stack.sequences.len(), 2);
    }
}

#[test]
fn describe_prints_descriptions_and_warns_when_missing() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-describe-test-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join(STACK_FILE_NAME),
        serde_json::to_string(&json!({
            "components": [
                {
                    "name": "api",
                    "aliases": ["backend"],
                    "description": "Backend API service"
                },
                {"name": "worker"}
            ],
            "sequences": {
                "start": {
                    "aliases": ["up"],
                    "description": "Start all services",
                    "callables": []
                },
                "empty": {"callables": []}
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let component = std::process::Command::new(env!("CARGO_BIN_EXE_unstack"))
        .args(["describe", "component", "backend"])
        .current_dir(&directory)
        .output()
        .unwrap();
    assert!(component.status.success());
    assert_eq!(
        String::from_utf8(component.stdout).unwrap(),
        "Backend API service\n"
    );

    let sequence = std::process::Command::new(env!("CARGO_BIN_EXE_unstack"))
        .args(["describe", "sequence", "up"])
        .current_dir(&directory)
        .output()
        .unwrap();
    assert!(sequence.status.success());
    assert_eq!(
        String::from_utf8(sequence.stdout).unwrap(),
        "Start all services\n"
    );

    let warning = std::process::Command::new(env!("CARGO_BIN_EXE_unstack"))
        .args(["describe", "component", "worker"])
        .current_dir(&directory)
        .output()
        .unwrap();
    assert!(warning.status.success());
    assert_eq!(
        String::from_utf8(warning.stderr).unwrap(),
        "⚠️  No description provided for component 'worker'\n"
    );

    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn initializes_an_empty_stack_without_overwriting() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory =
        env::temp_dir().join(format!("unstack-init-test-{}-{unique}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join(STACK_FILE_NAME);

    let loader = StackLoader::at(&path);
    loader.initialize().unwrap();

    let stack: Stack = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(stack.vars.is_empty());
    assert!(stack.inputs.is_empty());
    assert!(stack.overlays.is_empty());
    assert!(stack.paths.is_empty());
    assert!(stack.programs.is_empty());
    assert!(stack.components.is_empty());
    assert!(stack.sequences.is_empty());

    let mut stack = loader.load().unwrap();
    stack
        .register(Component::registered(
            "api".to_owned(),
            "services/api".to_owned(),
            vec!["backend".to_owned()],
        ))
        .unwrap();
    loader.save(&stack).unwrap();
    let saved = loader.load().unwrap();
    assert_eq!(saved.components[0].name, "api");
    assert_eq!(saved.components[0].aliases, ["backend"]);

    assert_eq!(
        loader.initialize().unwrap_err(),
        format!("{} already exists", path.display())
    );

    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn initializes_an_empty_yaml_stack() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-yaml-init-test-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join(STACK_YAML_FILE_NAME);
    let loader = StackLoader::at(&path);

    loader.initialize().unwrap();
    assert_eq!(loader.load().unwrap().components.len(), 0);
    assert!(std::fs::read_to_string(&path).unwrap().starts_with("vars:"));
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn reads_stack_from_the_current_directory() {
    let expected = env::current_dir().unwrap().join(STACK_FILE_NAME);
    assert_eq!(StackLoader::new().path().unwrap(), expected);
}

#[test]
fn deserializes_components_into_component_structs() {
    let component: Component = serde_json::from_value(json!({
        "name": "api",
        "description": "Backend API service",
        "aliases": ["backend"],
        "labels": ["service"],
        "rootDir": "services/api",
        "commands": {"start": "echo start"}
    }))
    .unwrap();

    assert_eq!(component.name, "api");
    assert_eq!(
        component.description.as_deref(),
        Some("Backend API service")
    );
    assert_eq!(component.aliases, ["backend"]);
    assert_eq!(component.labels, ["service"]);
    assert_eq!(component.root_dir.as_deref(), Some("services/api"));
    assert_eq!(component.commands["start"], "echo start");
}

#[test]
fn formats_component_details_for_terminal_display() {
    let component: Component = serde_json::from_value(json!({
        "name": "api",
        "description": "Backend API service",
        "aliases": ["backend"],
        "labels": ["service"],
        "rootDir": "services/api",
        "commands": {
            "start": "echo start",
            "stop": "echo stop"
        }
    }))
    .unwrap();

    assert_eq!(
        component.format_details(),
        "Component: api\nDescription: Backend API service\nAliases: backend\nLabels: service\nRoot directory: services/api\n\nCommands:\n  start: echo start\n  stop: echo stop"
    );
}

#[test]
fn resolves_aliases_without_reordering_or_duplicating_components() {
    let stack: Stack = serde_json::from_value(json!({
        "components": [
            {"name": "api", "aliases": ["backend"]},
            {"name": "web", "aliases": ["frontend"]}
        ]
    }))
    .unwrap();

    let resolved = stack
        .resolve_components(&[
            "frontend".to_owned(),
            "api".to_owned(),
            "backend".to_owned(),
        ])
        .unwrap();

    let names: Vec<_> = resolved
        .iter()
        .map(|component| component.name().unwrap())
        .collect();
    assert_eq!(names, ["api", "web"]);
}

#[test]
fn rejects_duplicate_component_identifiers() {
    let stack: Stack = serde_json::from_value(json!({
        "components": [
            {"name": "api", "aliases": ["service"]},
            {"name": "service"}
        ]
    }))
    .unwrap();

    let error = stack.resolve_components(&[]).unwrap_err();
    assert!(error.contains("duplicated by components 'api' and 'service'"));
}

#[test]
fn expands_command_component_and_template_references() {
    let component: Component = serde_json::from_value(json!({
        "name": "api",
        "rootDir": "services/api",
        "commands": {
            "base": "cargo run --manifest-path {{ self.rootDir }}/Cargo.toml",
            "serve": "{{ self.commands.base }} --profile {{ vars.profile }}"
        }
    }))
    .unwrap();
    let command = component
        .expand_command("serve", &[("profile".to_owned(), "release".to_owned())])
        .unwrap();

    assert_eq!(
        command,
        "cargo run --manifest-path services/api/Cargo.toml --profile release"
    );
}

#[test]
fn deserializes_and_validates_global_and_command_inputs() {
    let stack: Stack = serde_json::from_value(json!({
        "inputs": {
            "environment": {
                "description": "Deployment environment",
                "choices": ["development", "production"]
            }
        },
        "components": [{
            "name": "api",
            "commands": {
                "deploy": {
                    "command": "echo {{ inputs.environment }} {{ self.inputs.target }} {{ self.inputs.note }}",
                    "description": "Deploy the selected target",
                    "inputs": {
                        "target": {"choices": ["api", "worker"]},
                        "note": {
                            "description": "Optional release note",
                            "nullable": true
                        }
                    }
                },
                "stop": "echo stop"
            }
        }]
    }))
    .unwrap();

    assert!(!stack.inputs["environment"].nullable);
    assert_eq!(
        stack.inputs["environment"].description.as_deref(),
        Some("Deployment environment")
    );
    assert_eq!(
        stack.components[0].commands["deploy"].description(),
        Some("Deploy the selected target")
    );
    assert_eq!(
        stack.components[0].commands["deploy"].inputs().unwrap()["target"]
            .choices
            .as_ref()
            .unwrap(),
        &["api", "worker"]
    );
    assert_eq!(stack.components[0].commands["stop"].command(), "echo stop");
    stack.validate().unwrap();
}

#[test]
fn resolves_cli_inputs_and_enforces_required_nullable_and_choice_rules() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-input-test-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join(STACK_FILE_NAME),
        serde_json::to_string(&json!({
            "inputs": {
                "environment": {
                    "description": "Deployment environment",
                    "choices": ["development", "production"]
                }
            },
            "components": [{
                "name": "api",
                "commands": {
                    "deploy": {
                        "command": "echo {{ inputs.environment }} {{ self.inputs.target }} [{{ self.inputs.note }}]",
                        "inputs": {
                            "target": {"choices": ["api", "worker"]},
                            "note": {"nullable": true}
                        }
                    }
                }
            }]
        }))
        .unwrap(),
    )
    .unwrap();

    let valid = std::process::Command::new(env!("CARGO_BIN_EXE_unstack"))
        .args([
            "deploy",
            "api",
            "--arg",
            "environment",
            "production",
            "--arg",
            "target",
            "api",
            "--dry-run",
            "--verbose",
        ])
        .current_dir(&directory)
        .output()
        .unwrap();
    assert!(valid.status.success());
    assert_eq!(
        String::from_utf8(valid.stdout).unwrap(),
        "🔎 Using base stack\n🧪 Would run: `echo production api []`\n"
    );

    let missing = std::process::Command::new(env!("CARGO_BIN_EXE_unstack"))
        .args(["deploy", "api", "--arg", "target", "api", "--dry-run"])
        .current_dir(&directory)
        .output()
        .unwrap();
    assert!(!missing.status.success());
    assert_eq!(
        String::from_utf8(missing.stderr).unwrap(),
        "❌ Input 'environment' is required. Provide --arg environment <value> or use --interactive\n"
    );

    let invalid = std::process::Command::new(env!("CARGO_BIN_EXE_unstack"))
        .args([
            "run",
            "c.api.deploy",
            "--arg",
            "environment",
            "staging",
            "--arg",
            "target",
            "api",
            "--dry-run",
        ])
        .current_dir(&directory)
        .output()
        .unwrap();
    assert!(!invalid.status.success());
    assert!(String::from_utf8(invalid.stdout).unwrap().contains(
        "Invalid value 'staging' for input 'environment'. Expected one of: development, production"
    ));

    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn expands_environment_variable_references() {
    let component: Component = serde_json::from_value(json!({
        "name": "api",
        "commands": {"show-path": "echo {{ env.PATH }}"}
    }))
    .unwrap();

    assert_eq!(
        component.expand_command("show-path", &[]).unwrap(),
        format!("echo {}", env::var("PATH").unwrap())
    );
}

#[test]
fn reports_missing_environment_variables() {
    let key = format!(
        "UNSTACK_MISSING_ENV_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let component: Component = serde_json::from_value(json!({
        "name": "api",
        "commands": {"start": format!("echo {{{{ env.{key} }}}}")}
    }))
    .unwrap();

    let error = component.expand_command("start", &[]).unwrap_err();
    assert!(error.contains(&format!("Environment variable '{key}' is unavailable")));
}

#[test]
fn resolves_referenced_paths_relative_to_the_stack_file() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-path-template-test-{}-{unique}",
        std::process::id()
    ));
    let fixtures = directory.join("fixtures");
    std::fs::create_dir_all(&fixtures).unwrap();
    let fixture = fixtures.join("api.txt");
    std::fs::write(&fixture, "fixture").unwrap();
    let stack_path = directory.join(STACK_FILE_NAME);
    std::fs::write(
        &stack_path,
        serde_json::to_string(&json!({
            "path": {"api-fixture": "fixtures/api.txt"},
            "components": [{
                "name": "api",
                "commands": {"show": "echo {{ paths.{{ self.name }}-fixture }}"}
            }]
        }))
        .unwrap(),
    )
    .unwrap();

    let stack = StackLoader::at(&stack_path).load().unwrap();
    let command = stack
        .expand_component_command(&stack.components[0], "show", &stack.template_vars())
        .unwrap();
    assert_eq!(
        command,
        format!(
            "echo {}",
            std::fs::canonicalize(&fixture).unwrap().display()
        )
    );

    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn rejects_undefined_and_nonexistent_path_references() {
    let stack: Stack = serde_json::from_value(json!({
        "path": {"missing": "a-file-that-does-not-exist"},
        "components": [{
            "name": "api",
            "commands": {
                "undefined": "echo {{ paths.unknown }}",
                "missing": "echo {{ paths.missing }}"
            }
        }]
    }))
    .unwrap();
    let component = &stack.components[0];

    assert_eq!(
        stack
            .expand_component_command(component, "undefined", &[])
            .unwrap_err(),
        "Path 'unknown' is not defined in the top-level 'path' field"
    );
    assert!(
        stack
            .expand_component_command(component, "missing", &[])
            .unwrap_err()
            .contains("Path 'missing' does not reference an existing file or directory")
    );
}

#[test]
fn expands_referenced_program_commands() {
    let stack: Stack = serde_json::from_value(json!({
        "programs": {
            "shell": {
                "command": "sh",
                "checks": {
                    "installed": "command -v sh >/dev/null 2>&1",
                    "can-run": "sh -c 'exit 0'"
                }
            }
        },
        "components": [{
            "name": "api",
            "commands": {"start": "{{ programs.shell }} -c 'echo started'"}
        }]
    }))
    .unwrap();

    assert_eq!(
        stack
            .expand_component_command(&stack.components[0], "start", &[])
            .unwrap(),
        "sh -c 'echo started'"
    );
    stack.validate().unwrap();
}

#[test]
fn rejects_missing_or_incomplete_program_definitions() {
    let missing: Stack = serde_json::from_value(json!({
        "components": [{
            "name": "api",
            "commands": {"start": "{{ programs.docker }} compose up"}
        }]
    }))
    .unwrap();
    assert_eq!(
        missing.validate().unwrap_err(),
        "Program 'docker' is not defined in the top-level 'programs' field"
    );

    let no_checks: Stack = serde_json::from_value(json!({
        "programs": {"docker": {"command": "docker"}},
        "components": [{
            "name": "api",
            "commands": {"start": "{{ programs.docker }} compose up"}
        }]
    }))
    .unwrap();
    assert_eq!(
        no_checks.validate().unwrap_err(),
        "Program 'docker' must define at least one check"
    );
}

#[test]
fn runs_ordered_program_checks_once_per_invocation() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let marker = env::temp_dir().join(format!(
        "unstack-program-check-test-{}-{unique}",
        std::process::id()
    ));
    let stack: Stack = serde_json::from_value(json!({
        "programs": {
            "shell": {
                "command": "true",
                "checks": {
                    "first": format!("printf first >> {}", marker.display()),
                    "second": format!("printf second >> {}", marker.display())
                }
            }
        },
        "components": [{
            "name": "api",
            "commands": {
                "one": "{{ programs.shell }}",
                "two": "{{ programs.shell }}"
            }
        }]
    }))
    .unwrap();

    stack.validate().unwrap();
    assert!(
        !marker.exists(),
        "validation must not execute program checks"
    );
    let report = stack.execute_callables(
        &[
            Callable::Component {
                component: "api".to_owned(),
                command: "one".to_owned(),
            },
            Callable::Component {
                component: "api".to_owned(),
                command: "two".to_owned(),
            },
        ],
        RunOptions::default(),
    );
    assert!(!report.has_failures());
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "firstsecond");
    std::fs::remove_file(marker).unwrap();
}

#[test]
fn stops_before_running_a_command_when_a_program_check_fails() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let marker = env::temp_dir().join(format!(
        "unstack-program-failure-test-{}-{unique}",
        std::process::id()
    ));
    let stack: Stack = serde_json::from_value(json!({
        "programs": {
            "docker": {
                "command": "docker",
                "checks": {"daemon-running": "exit 7"}
            }
        },
        "components": [{
            "name": "api",
            "commands": {
                "build": format!("{{{{ programs.docker }}}}; touch {}", marker.display())
            }
        }]
    }))
    .unwrap();

    let report = stack.execute_callables(
        &[Callable::Component {
            component: "api".to_owned(),
            command: "build".to_owned(),
        }],
        RunOptions::default(),
    );
    assert!(report.has_failures());
    assert!(report.first_failure().unwrap().contains(
        "Program check 'daemon-running' failed for 'docker': command exited with status"
    ));
    assert!(!marker.exists());
}

#[test]
fn rejects_commands_with_unresolved_variables() {
    let component: Component = serde_json::from_value(json!({
        "name": "api",
        "commands": {
            "start": "echo {{ missing }} {{ self.unknown }} {{ missing }}"
        }
    }))
    .unwrap();
    let error = component.expand_command("start", &[]).unwrap_err();

    assert_eq!(
        error,
        "Command 'start' for component 'api' has unresolved variables: {{ missing }}, {{ self.unknown }}"
    );
}

#[test]
fn validates_all_component_commands() {
    let valid: Stack = serde_json::from_value(json!({
        "vars": {"environment": "development"},
        "components": [{
            "name": "api",
            "commands": {
                "start": "echo {{ self.name }} in {{ vars.environment }}"
            }
        }]
    }))
    .unwrap();
    assert!(valid.validate().is_ok());

    let invalid: Stack = serde_json::from_value(json!({
        "components": [{
            "name": "api",
            "commands": {"start": "echo {{ missing }}"}
        }]
    }))
    .unwrap();
    assert_eq!(
        invalid.validate().unwrap_err(),
        "Command 'start' for component 'api' has unresolved variables: {{ missing }}"
    );
}

#[test]
fn rejects_global_variables_without_the_vars_namespace() {
    let stack: Stack = serde_json::from_value(json!({
        "vars": {"environment": "development"},
        "components": [{
            "name": "api",
            "commands": {"start": "echo {{ environment }}"}
        }]
    }))
    .unwrap();

    assert_eq!(
        stack.validate().unwrap_err(),
        "Command 'start' for component 'api' has unresolved variables: {{ environment }}"
    );
}

#[test]
fn registers_a_typed_component_and_rejects_duplicate_identifiers() {
    let mut stack: Stack = serde_json::from_value(json!({
        "components": [{"name": "api", "aliases": ["backend"]}]
    }))
    .unwrap();

    stack
        .register(Component::registered(
            "web".to_owned(),
            "services/web".to_owned(),
            vec!["frontend".to_owned()],
        ))
        .unwrap();

    assert_eq!(stack.components[1].name, "web");
    assert!(stack.components[1].description.is_none());
    assert_eq!(stack.components[1].aliases, ["frontend"]);
    assert_eq!(
        stack.components[1].root_dir.as_deref(),
        Some("services/web")
    );

    let error = stack
        .register(Component::registered(
            "duplicate".to_owned(),
            "services/duplicate".to_owned(),
            vec!["backend".to_owned()],
        ))
        .unwrap_err();
    assert!(error.contains("duplicated by components 'api' and 'duplicate'"));
    assert_eq!(stack.components.len(), 2);
}

#[test]
fn unregisters_components_by_name_or_root_dir() {
    let mut stack: Stack = serde_json::from_value(json!({
        "components": [
            {"name": "api", "aliases": ["backend"], "rootDir": "services/api"},
            {"name": "web", "rootDir": "services/web"}
        ]
    }))
    .unwrap();

    let error = stack.unregister("backend", false).unwrap_err();
    assert_eq!(error, "No component is named 'backend'");

    let removed = stack.unregister("services/api", true).unwrap();
    assert_eq!(removed.name, "api");
    assert_eq!(stack.components.len(), 1);

    let removed = stack.unregister("web", false).unwrap();
    assert_eq!(removed.root_dir.as_deref(), Some("services/web"));
    assert!(stack.components.is_empty());
}

#[test]
fn runs_nested_sequences_and_continues_after_command_failures() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let marker = env::temp_dir().join(format!(
        "unstack-sequence-test-{}-{unique}",
        std::process::id()
    ));
    let stack: Stack = serde_json::from_value(json!({
        "components": [{
            "name": "api",
            "commands": {
                "fail": "exit 7",
                "mark": format!("printf continued > {}", marker.display())
            }
        }],
        "sequences": {
            "inner": {
                "continueOnError": true,
                "callables": ["c.api.fail", "c.api.mark"]
            },
            "outer": {
                "callables": ["s.inner"]
            }
        }
    }))
    .unwrap();

    let report = stack.execute_callables(
        &[Callable::Sequence("outer".to_owned())],
        RunOptions::default(),
    );
    assert!(!report.has_failures());
    assert!(matches!(
        report.results[0].outcome,
        ExecutionOutcome::ToleratedFailure(_)
    ));
    assert_eq!(report.results[0].sequence_path, ["outer", "inner"]);
    assert_eq!(report.results[1].outcome, ExecutionOutcome::Succeeded);
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "continued");
    std::fs::remove_file(marker).unwrap();
}

#[test]
fn resolves_sequence_aliases_in_direct_and_nested_callables() {
    let stack: Stack = serde_json::from_value(json!({
        "components": [{
            "name": "api",
            "commands": {"start": "true"}
        }],
        "sequences": {
            "start-services": {
                "aliases": ["up"],
                "callables": ["c.api.start"]
            },
            "wrapper": {
                "callables": ["s.up"]
            }
        }
    }))
    .unwrap();

    let (name, sequence) = stack.resolve_sequence("up").unwrap();
    assert_eq!(name, "start-services");
    assert_eq!(sequence.aliases, ["up"]);

    let direct = stack.execute_callables(
        &[Callable::Sequence("up".to_owned())],
        RunOptions {
            dry_run: true,
            ..RunOptions::default()
        },
    );
    assert_eq!(direct.results[0].sequence_path, ["start-services"]);

    let nested = stack.execute_callables(
        &[Callable::Sequence("wrapper".to_owned())],
        RunOptions {
            dry_run: true,
            ..RunOptions::default()
        },
    );
    assert_eq!(
        nested.results[0].sequence_path,
        ["wrapper", "start-services"]
    );
}

#[test]
fn rejects_duplicate_sequence_identifiers_and_alias_cycles() {
    let duplicated: Stack = serde_json::from_value(json!({
        "components": [{"name": "api"}],
        "sequences": {
            "first": {"aliases": ["shared"]},
            "second": {"aliases": ["shared"]}
        }
    }))
    .unwrap();
    assert_eq!(
        duplicated.validate().unwrap_err(),
        "Sequence identifier 'shared' is duplicated by sequences 'first' and 'second'"
    );

    let cyclic: Stack = serde_json::from_value(json!({
        "components": [{"name": "api"}],
        "sequences": {
            "cycle": {"aliases": ["again"], "callables": ["s.again"]}
        }
    }))
    .unwrap();
    assert_eq!(
        cyclic
            .run_callables(&[Callable::Sequence("again".to_owned())])
            .unwrap_err(),
        "Sequence cycle detected: cycle -> cycle"
    );
}

#[test]
fn dry_run_expands_commands_without_executing_them() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let marker = env::temp_dir().join(format!(
        "unstack-dry-run-test-{}-{unique}",
        std::process::id()
    ));
    let stack: Stack = serde_json::from_value(json!({
        "programs": {
            "shell": {
                "command": "true",
                "checks": {"checked": format!("touch {}", marker.display())}
            }
        },
        "components": [{
            "name": "api",
            "commands": {
                "mark": format!("{{{{ programs.shell }}}}; printf ran > {}", marker.display())
            }
        }],
        "sequences": {
            "mark": {"callables": ["c.api.mark"]}
        }
    }))
    .unwrap();

    stack
        .run_callables_with_options(
            &[Callable::Sequence("mark".to_owned())],
            RunOptions {
                verbose: false,
                dry_run: true,
            },
        )
        .unwrap();
    assert!(!marker.exists());
}

#[test]
fn dry_run_reports_sequence_progress_and_qualified_commands() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-sequence-output-test-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join(STACK_FILE_NAME),
        serde_json::to_string(&json!({
            "components": [{
                "name": "api",
                "commands": {
                    "load": "minikube image load tapis/tms-api:local --overwrite"
                }
            }],
            "sequences": {
                "cycle-api": {"callables": ["c.api.load"]}
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_unstack"))
        .args(["run", "cycle-api", "--dry-run"])
        .current_dir(&directory)
        .output()
        .unwrap();

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "▶️  Starting sequence: cycle-api\n\
🧪 Would run (api.load): minikube image load tapis/tms-api:local --overwrite\n\
🏁 Finished sequence: cycle-api\n\
\n\
Execution summary\n\
\n\
🧪 cycle-api › api.load — would run\n\
\n\
0 succeeded, 0 allowed failures, 0 failed, 0 skipped, 1 would run\n"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn stops_strict_sequences_and_rejects_sequence_cycles() {
    let stack: Stack = serde_json::from_value(json!({
        "components": [{
            "name": "api",
            "commands": {"fail": "exit 9", "pass": "true"}
        }],
        "sequences": {
            "strict": {"callables": ["c.api.fail", "c.api.pass"]},
            "one": {"callables": ["s.two"]},
            "two": {"continueOnError": true, "callables": ["s.one"]}
        }
    }))
    .unwrap();

    let report = stack.execute_callables(
        &[Callable::Sequence("strict".to_owned())],
        RunOptions::default(),
    );
    assert!(report.has_failures());
    assert!(matches!(
        report.results[0].outcome,
        ExecutionOutcome::Failed(_)
    ));
    assert_eq!(report.results[1].outcome, ExecutionOutcome::Skipped);
    assert_eq!(
        stack
            .run_callables(&[Callable::Sequence("one".to_owned())])
            .unwrap_err(),
        "Sequence cycle detected: one -> two -> one"
    );
}

#[test]
fn strict_failure_prints_a_summary_and_returns_a_failure_status() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-failure-summary-test-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join(STACK_FILE_NAME),
        serde_json::to_string(&json!({
            "components": [{
                "name": "api",
                "commands": {"fail": "exit 5", "skip": "true"}
            }],
            "sequences": {
                "strict": {"callables": ["c.api.fail", "c.api.skip"]}
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_unstack"))
        .args(["run", "strict"])
        .current_dir(&directory)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();

    assert!(!output.status.success());
    assert!(stdout.contains("❌ strict › api.fail — command failed with status"));
    assert!(stdout.contains("⏭️  strict › api.skip — skipped"));
    assert!(stdout.contains("0 succeeded, 0 allowed failures, 1 failed, 1 skipped"));
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn deserializes_command_and_sequence_confirmations() {
    let stack: Stack = serde_json::from_value(json!({
        "components": [{
            "name": "api",
            "commands": {
                "deploy": {
                    "command": "true",
                    "confirmation": {
                        "message": "Deploy the API?",
                        "expect": "DEPLOY"
                    }
                }
            }
        }],
        "sequences": {
            "release": {
                "confirmation": {},
                "callables": ["c.api.deploy"]
            }
        }
    }))
    .unwrap();

    let confirmation = stack.components[0].commands["deploy"]
        .confirmation()
        .unwrap();
    assert_eq!(confirmation.message.as_deref(), Some("Deploy the API?"));
    assert_eq!(confirmation.expect.as_deref(), Some("DEPLOY"));
    assert_eq!(
        stack.sequences["release"].confirmation,
        Some(Confirmation::default())
    );
}

#[test]
fn detailed_command_requires_its_expected_confirmation_text() {
    use std::{io::Write, process::Stdio};

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-command-confirmation-test-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join(STACK_FILE_NAME),
        serde_json::to_string(&json!({
            "components": [{
                "name": "api",
                "commands": {
                    "deploy": {
                        "command": "touch confirmed",
                        "confirmation": {"expect": "DEPLOY"}
                    }
                }
            }]
        }))
        .unwrap(),
    )
    .unwrap();

    let run = |input: &[u8]| {
        let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_unstack"))
            .args(["deploy", "api"])
            .current_dir(&directory)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        child.wait_with_output().unwrap()
    };

    let declined = run(b"deploy\n\n");
    assert!(declined.status.success());
    assert!(!directory.join("confirmed").exists());
    let declined_stderr = String::from_utf8(declined.stderr).unwrap();
    assert!(declined_stderr.contains("Confirmation did not match. Try again."));
    assert!(declined_stderr.contains("🛑 Aborted: command api.deploy was not run."));

    let output = run(b"deploy\nDEPLOY\n");

    assert!(output.status.success());
    assert!(directory.join("confirmed").exists());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("Confirmation did not match. Try again.")
    );
    assert!(
        String::from_utf8(output.stdout).unwrap().contains(
            "Are you sure you want to run command api.deploy?\nType 'DEPLOY' to confirm, or press Enter to abort:"
        )
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn declining_sequence_confirmation_skips_its_commands() {
    use std::{io::Write, process::Stdio};

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = env::temp_dir().join(format!(
        "unstack-sequence-confirmation-test-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join(STACK_FILE_NAME),
        serde_json::to_string(&json!({
            "components": [{
                "name": "api",
                "commands": {"deploy": "touch deployed"}
            }],
            "sequences": {
                "release": {
                    "confirmation": {"message": "Release now?"},
                    "callables": ["c.api.deploy"]
                }
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_unstack"))
        .args(["run", "release"])
        .current_dir(&directory)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"n\n").unwrap();
    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();

    assert!(output.status.success());
    assert!(!directory.join("deployed").exists());
    assert!(stdout.contains("Release now? [y/N]:"));
    assert!(stdout.contains("⏭️  release › api.deploy — skipped"));
    assert!(stderr.contains("🛑 Aborted: sequence release was not run."));
    std::fs::remove_dir_all(directory).unwrap();
}
