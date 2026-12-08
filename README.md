# Unstack

Unstack is a component-aware command orchestration tool that provides a consistent CLI for defining, configuring, composing, and running development and operational workflows across a project.

Unstack lets a project describe its components, commands, dependencies, inputs, environment overlays, prerequisite checks, and multi-component sequences in a single version-controlled stack file (stack.yaml|json). Developers and automated systems can then run those workflows through one consistent CLI while retaining the behavior of the underlying tools.

## Install

Install the `unstack` CLI from this directory with Cargo:

```sh
cargo install --path .
```

Make sure Cargo's binary directory is on your `PATH`:

```sh
source "$HOME/.cargo/env"
```

Verify the installation:

```sh
unstack --help
```

## Sequences

Unstack accepts `stack.json`, `stack.yaml`, or `stack.yml`. Keep only one stack file in a directory. Create one with:

```sh
unstack init
unstack init --format yaml
```

Complete examples are available in `examples/json` and `examples/yaml`.

## Overlays

Define overlays by name with a path and optional description:

```yaml
overlays:
  local:
    path: ./unstack/overlays/local.yaml
    description: Local development overrides
  production:
    path: /etc/unstack/production.yaml
```

Relative overlay paths resolve directly from the directory containing the stack
file. No directory prefix is added. Absolute paths are preserved. Overlay paths
are not required to exist until an overlay is requested.

Apply an overlay to any read or execution command with the global option:

```sh
unstack --overlay local build api
unstack run cycle-api --overlay local
unstack components validate --overlay local
```

Repeat the option to compose overlays. They are applied left-to-right, so later
overlays take precedence:

```sh
unstack --overlay local --overlay developer build api
```

Overlay files are partial JSON or YAML stacks. Maps merge by key, sequences and
programs with the same name are replaced, components merge by component name,
and component commands merge by command name. Fields explicitly supplied for a
component replace the base value. Registering or unregistering components while
an overlay is active is rejected to prevent merged configuration from being
written into the base stack.

## Template values

Use `vars` for stack values, `env` for local environment variables, and `paths`
for named files or directories:

```yaml
vars:
  environment: development
path:
  api-spec: ./specs/api.yaml

components:
  - name: api
    commands:
      inspect: "echo {{ vars.environment }} {{ env.HOME }} {{ paths.api-spec }}"
```

The top-level configuration field is named `path`; references use
`{{ paths.<name> }}`. Relative paths are resolved from the directory containing
the stack file. A referenced path must exist before its command can run.

## Inputs

Inputs are runtime values rather than static stack variables. Define global
inputs at the top level and reference them with `{{ inputs.<name> }}`:

```yaml
inputs:
  environment:
    description: Deployment environment
    choices:
      - development
      - production
```

Define command inputs on a detailed command and reference them with
`{{ self.inputs.<name> }}`:

```yaml
components:
  - name: api
    commands:
      deploy:
        command: "deploy {{ self.inputs.target }} to {{ inputs.environment }} {{ self.inputs.note }}"
        description: Deploy a component to an environment
        inputs:
          target:
            description: Component to deploy
            choices: [api, worker]
          note:
            description: Optional release note
            nullable: true
```

Execution is non-interactive by default. Supply values with repeatable `--arg`
flags:

```sh
unstack deploy api --arg environment production --arg target api
```

Missing nullable inputs become empty strings. Missing required inputs fail before
the command runs, and supplied choice values are validated. Add `--interactive`
to prompt for missing values; choice inputs use a selection list, and nullable
choices include a `-- None --` entry.

Define programs with an expansion command and an ordered set of named checks:

```yaml
programs:
  docker:
    command: docker
    checks:
      installed: "docker --version"
      daemon-running: "docker info"

components:
  - name: api
    commands:
      build: "{{ programs.docker }} build ."
```

Unstack runs the checks in declaration order immediately before the first use
of a program. A successful program is checked only once per invocation. Checks
may use `vars`, `env`, and `paths` templates. Validation and dry runs expand and
verify program definitions without executing their checks.

Show a configured description with:

```sh
unstack describe component api
unstack describe sequence start
```

Define ordered component commands and nested sequences in the stack file:

```json
{
  "sequences": {
    "start": {
      "callables": ["c.api.start", "component.ui.start"]
    },
    "restart": {
      "callables": ["c.api.stop", "s.start"]
    }
  }
}
```

Run sequences by bare or qualified name, and mix them with direct component commands:

```sh
unstack run start
unstack run sequence.start
unstack run c.api.stop s.start
unstack run start --verbose
unstack run start --dry-run
```

Set `"continueOnError": true` on a sequence to continue after a component command fails.
Every `unstack run` invocation ends with a summary of succeeded, allowed-failure,
failed, skipped, and dry-run commands. Strict failures return a nonzero exit status.

To reinstall after making changes:

```sh
cargo install --path . --force
```

## Shell completion

For Zsh, add Unstack's dynamic completions to your shell:

```sh
echo 'source <(COMPLETE=zsh unstack)' >> "$HOME/.zshrc"
source "$HOME/.zshrc"
```

For Bash, use the equivalent setup:

```sh
echo 'source <(COMPLETE=bash unstack)' >> "$HOME/.bashrc"
source "$HOME/.bashrc"
```

Component names are completed from the current directory's stack file.
Directory completion is used for registration paths and for
`unstack components unregister --path`.
