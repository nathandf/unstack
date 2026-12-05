use std::io::{self, Write};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Confirmation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<String>,
}

impl Confirmation {
    pub fn validate(&self) -> Result<(), String> {
        if self
            .expect
            .as_ref()
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err("confirmation.expect must not be empty".to_owned());
        }
        Ok(())
    }

    pub(crate) fn prompt(&self, kind: &str, name: &str) -> Result<bool, String> {
        self.validate()?;
        let message = self
            .message
            .as_deref()
            .map(str::trim)
            .filter(|message| !message.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Are you sure you want to run {kind} {name}?"));

        match self.expect.as_deref() {
            Some(expected) => {
                println!("{message}");
                loop {
                    print!("Type '{expected}' to confirm, or press Enter to abort: ");
                    io::stdout().flush().map_err(|error| {
                        format!("failed to display confirmation prompt: {error}")
                    })?;
                    let response = Self::read_response()?;
                    if response == expected {
                        return Ok(true);
                    }
                    if response.is_empty() {
                        eprintln!("🛑 Aborted: {kind} {name} was not run.");
                        return Ok(false);
                    }
                    eprintln!("Confirmation did not match. Try again.");
                }
            }
            None => loop {
                print!("{message} [y/N]: ");
                io::stdout()
                    .flush()
                    .map_err(|error| format!("failed to display confirmation prompt: {error}"))?;
                match Self::read_response()?.to_ascii_lowercase().as_str() {
                    "y" | "yes" => return Ok(true),
                    "" | "n" | "no" => {
                        eprintln!("🛑 Aborted: {kind} {name} was not run.");
                        return Ok(false);
                    }
                    _ => eprintln!("Please enter 'y' or 'n'."),
                }
            },
        }
    }

    fn read_response() -> Result<String, String> {
        let mut response = String::new();
        let bytes = io::stdin()
            .read_line(&mut response)
            .map_err(|error| format!("failed to read confirmation response: {error}"))?;
        if bytes == 0 {
            return Err("confirmation required, but no response was available".to_owned());
        }
        Ok(response.trim_end_matches(['\r', '\n']).to_owned())
    }
}
