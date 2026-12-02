use std::process::ExitCode;

fn main() -> ExitCode {
    match unstack::Unstack::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("❌ {error}");
            ExitCode::FAILURE
        }
    }
}
