//! JSONBro in the terminal.

mod app;
mod dialogs;
mod diff;
mod document;
mod files;
mod graph;
mod history;
mod outline;
mod source;
mod terminal;
mod text;
mod theme;
mod ui;

use app::{App, Settings};
use clap::Parser;
use document::Reading;
use history::History;
use std::error::Error;
use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::process::ExitCode;

/// Read, picture and compare JSON in the terminal, even when it is broken.
///
/// With one file, or JSON piped in, shows it formatted and lists every repair. With two
/// files, compares them. Without any, starts empty: paste JSON, or press o to open a file.
#[derive(Parser)]
#[command(name = "jsonbro", version)]
struct Args {
    /// One file to open, or two to compare. `-` is standard input.
    #[arg(num_args = 0..=2)]
    files: Vec<PathBuf>,
    /// Read one document per line. Files ending in .ndjson or .jsonl always are.
    #[arg(short, long)]
    lines: bool,
    /// Spaces for each level.
    #[arg(short, long, value_name = "SPACES", default_value_t = 2, value_parser = clap::value_parser!(u8).range(0..=16))]
    indent: u8,
    /// Leave out of comparisons what is only in the second document.
    #[arg(short, long)]
    strict: bool,
    /// Neither read nor write the history of files and documents.
    #[arg(long)]
    no_history: bool,
    /// Leave the mouse to the terminal, for selecting text with it.
    #[arg(long)]
    no_mouse: bool,
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("jsonbro: {}", text::printable(&error.to_string()));
            ExitCode::FAILURE
        }
    }
}

fn run(mut args: Args) -> Result<(), Box<dyn Error>> {
    if !io::stdout().is_terminal() {
        return Err("needs a terminal to draw on, but standard output is redirected".into());
    }
    if args.files.is_empty() && !io::stdin().is_terminal() {
        args.files.push("-".into());
    }
    if args.files.len() == 2 && args.files.iter().all(|file| file.as_os_str() == "-") {
        return Err("standard input can only be one of the two documents".into());
    }
    let settings = Settings {
        how: Reading {
            lines: args.lines,
            indent: args.indent.into(),
        },
        strict: args.strict,
    };
    let file = History::default_file().filter(|_| !args.no_history);
    let (history, problem) = match file.map(History::open) {
        None => (History::default(), None),
        Some(Ok(history)) => (history, None),
        // Go on without, and leave the file alone.
        Some(Err(error)) => (History::default(), Some(error)),
    };
    let mut app = App::new(settings, history);
    app::start(&mut app, &args.files)?;
    if let Some(error) = problem {
        app.fail(format!(
            "The history cannot be read and is not kept: {error}"
        ));
    }
    terminal::run(&mut app, !args.no_mouse)?;
    Ok(())
}
