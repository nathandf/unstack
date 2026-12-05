use std::{fmt, fmt::Write, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

use crate::confirmation::Confirmation;

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sequence {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmation: Option<Confirmation>,
    #[serde(default)]
    pub continue_on_error: Option<bool>,
    #[serde(default)]
    pub callables: Vec<Callable>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RunOptions {
    pub verbose: bool,
    pub dry_run: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ExecutionReport {
    pub results: Vec<ExecutionResult>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionResult {
    pub callable: String,
    pub sequence_path: Vec<String>,
    pub outcome: ExecutionOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutionOutcome {
    Succeeded,
    Failed(String),
    ToleratedFailure(String),
    Skipped,
    WouldRun,
}

impl ExecutionReport {
    pub fn has_failures(&self) -> bool {
        self.results
            .iter()
            .any(|result| matches!(result.outcome, ExecutionOutcome::Failed(_)))
    }

    pub fn first_failure(&self) -> Option<&str> {
        self.results
            .iter()
            .find_map(|result| match &result.outcome {
                ExecutionOutcome::Failed(error) => Some(error.as_str()),
                _ => None,
            })
    }

    pub fn render(&self) -> String {
        let mut output = String::from("Execution summary\n\n");
        for result in &self.results {
            let label = if result.sequence_path.is_empty() {
                result.callable.clone()
            } else {
                format!("{} › {}", result.sequence_path.join(" › "), result.callable)
            };
            match &result.outcome {
                ExecutionOutcome::Succeeded => {
                    writeln!(output, "✅ {label}").expect("writing to a string cannot fail");
                }
                ExecutionOutcome::Failed(error) => {
                    writeln!(output, "❌ {label} — {error}")
                        .expect("writing to a string cannot fail");
                }
                ExecutionOutcome::ToleratedFailure(error) => {
                    writeln!(output, "⚠️  {label} — {error}")
                        .expect("writing to a string cannot fail");
                }
                ExecutionOutcome::Skipped => {
                    writeln!(output, "⏭️  {label} — skipped")
                        .expect("writing to a string cannot fail");
                }
                ExecutionOutcome::WouldRun => {
                    writeln!(output, "🧪 {label} — would run")
                        .expect("writing to a string cannot fail");
                }
            }
        }

        let succeeded = self.count(|outcome| matches!(outcome, ExecutionOutcome::Succeeded));
        let allowed =
            self.count(|outcome| matches!(outcome, ExecutionOutcome::ToleratedFailure(_)));
        let failed = self.count(|outcome| matches!(outcome, ExecutionOutcome::Failed(_)));
        let skipped = self.count(|outcome| matches!(outcome, ExecutionOutcome::Skipped));
        let would_run = self.count(|outcome| matches!(outcome, ExecutionOutcome::WouldRun));
        write!(
            output,
            "\n{succeeded} succeeded, {allowed} allowed failures, {failed} failed, {skipped} skipped, {would_run} would run"
        )
        .expect("writing to a string cannot fail");
        output
    }

    pub(crate) fn push(
        &mut self,
        callable: String,
        sequence_path: &[String],
        outcome: ExecutionOutcome,
    ) -> usize {
        let index = self.results.len();
        self.results.push(ExecutionResult {
            callable,
            sequence_path: sequence_path.to_vec(),
            outcome,
        });
        index
    }

    pub(crate) fn allow_failure(&mut self, index: usize) {
        let Some(result) = self.results.get_mut(index) else {
            return;
        };
        if let ExecutionOutcome::Failed(error) = &result.outcome {
            result.outcome = ExecutionOutcome::ToleratedFailure(error.clone());
        }
    }

    fn count(&self, predicate: impl Fn(&ExecutionOutcome) -> bool) -> usize {
        self.results
            .iter()
            .filter(|result| predicate(&result.outcome))
            .count()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Callable {
    Sequence(String),
    Component { component: String, command: String },
}

impl FromStr for Callable {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let parts: Vec<&str> = value.split('.').collect();
        let invalid = || {
            format!(
                "Invalid callable '{value}'. Expected '<sequence>', 'sequence.<sequence>', 's.<sequence>', 'component.<component>.<command>', or 'c.<component>.<command>'"
            )
        };

        match parts.as_slice() {
            [sequence] if !sequence.is_empty() => Ok(Self::Sequence((*sequence).to_owned())),
            ["sequence" | "s", sequence] if !sequence.is_empty() => {
                Ok(Self::Sequence((*sequence).to_owned()))
            }
            ["component" | "c", component, command]
                if !component.is_empty() && !command.is_empty() =>
            {
                Ok(Self::Component {
                    component: (*component).to_owned(),
                    command: (*command).to_owned(),
                })
            }
            _ => Err(invalid()),
        }
    }
}

impl fmt::Display for Callable {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sequence(sequence) => write!(formatter, "sequence.{sequence}"),
            Self::Component { component, command } => {
                write!(formatter, "component.{component}.{command}")
            }
        }
    }
}

impl Serialize for Callable {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Callable {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        String::deserialize(deserializer)?
            .parse()
            .map_err(D::Error::custom)
    }
}
