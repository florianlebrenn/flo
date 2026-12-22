//! flo: command-line client for https://florianlebrenn.fr.

mod api;
mod summary;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// Exit status when the API can't be reached or answers with an error.
const EXIT_API: u8 = 1;
/// Exit status for a bad invocation, as clap uses for its own errors.
const EXIT_USAGE: u8 = 2;
/// Exit status when the API answers with something this version can't read.
const EXIT_RESPONSE: u8 = 3;

#[derive(Parser)]
#[command(
    name = "flo",
    version,
    about = "Query Florian LE BRENN's public portfolio API"
)]
struct Cli {
    /// API base URL (https://, or http:// for localhost only)
    #[arg(long, global = true, env = "FLO_BASE_URL", default_value = api::DEFAULT_BASE_URL)]
    base_url: String,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// The CV
    Cv {
        #[command(subcommand)]
        command: CvCommand,
    },
}

#[derive(Subcommand)]
enum CvCommand {
    /// Public summary: title, domains, skills, experience, availability
    Summary {
        /// Print the API's JSON unchanged
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, message)) => {
            // Error text can quote the server (a URL, a header): keep it inert too.
            eprintln!("flo: {}", summary::terminal_safe(&message));
            ExitCode::from(code)
        }
    }
}

fn run(cli: Cli) -> Result<(), (u8, String)> {
    let client = api::Client::new(&cli.base_url).map_err(|e| (EXIT_USAGE, e.to_string()))?;
    match cli.command {
        Command::Cv {
            command: CvCommand::Summary { json },
        } => {
            let body = client
                .get("/cv/summary")
                .map_err(|e| (EXIT_API, e.to_string()))?;
            // Parse even for --json, so a proxy's HTML page never passes for an answer.
            let parsed = summary::parse(&body).map_err(|e| (EXIT_RESPONSE, e.to_string()))?;
            if json {
                // The JSON is printed unchanged, so it must not carry characters
                // that drive a terminal (DEL, C1, CR, bidi overrides: JSON allows them).
                if body
                    .chars()
                    .any(|c| summary::is_unsafe_char(c) && !matches!(c, '\n' | '\t'))
                {
                    return Err((
                        EXIT_RESPONSE,
                        "unexpected response from the API: control characters in the JSON".into(),
                    ));
                }
                println!("{}", body.trim_end());
            } else {
                print!("{}", summary::render(&parsed));
            }
        }
    }
    Ok(())
}
