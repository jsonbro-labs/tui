//! JSONBro in the terminal.

mod app;
mod config;
mod dialogs;
mod diff;
mod document;
mod files;
mod graph;
mod history;
mod icons;
mod outline;
mod source;
mod terminal;
mod text;
mod theme;
mod ui;

use app::{App, Settings};
use clap::Parser;
use config::{Config, Visual};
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
    /// Spaces for each level, 2 unless configured.
    #[arg(short, long, value_name = "SPACES", value_parser = clap::value_parser!(u8).range(0..=16))]
    indent: Option<u8>,
    /// Leave out of comparisons what is only in the second document.
    #[arg(short, long, overrides_with = "no_strict")]
    strict: bool,
    /// Compare everything, whatever the configuration says.
    #[arg(long, overrides_with = "strict")]
    no_strict: bool,
    /// Neither read nor write the history of files and documents.
    #[arg(long)]
    no_history: bool,
    /// Leave the mouse to the terminal, for selecting text with it.
    #[arg(long)]
    no_mouse: bool,
    /// Read settings from this file instead of ~/.config/jsonbro/config.yaml.
    #[arg(long, value_name = "FILE")]
    config: Option<PathBuf>,
    /// Ignore the settings file.
    #[arg(long, conflicts_with = "config")]
    no_config: bool,
    /// Write a settings file to start from, and exit.
    #[arg(long, conflicts_with = "no_config")]
    init_config: bool,
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // What is wrong with the settings takes several lines.
            for line in format!("jsonbro: {error}").lines() {
                eprintln!("{}", text::printable(line));
            }
            ExitCode::FAILURE
        }
    }
}

fn run(mut args: Args) -> Result<(), Box<dyn Error>> {
    if args.init_config {
        let path = config::create(args.config.as_deref())?;
        println!("{}", path.display());
        return Ok(());
    }
    if !io::stdout().is_terminal() {
        return Err("needs a terminal to draw on, but standard output is redirected".into());
    }
    if args.files.is_empty() && !io::stdin().is_terminal() {
        args.files.push("-".into());
    }
    if args.files.len() == 2 && args.files.iter().all(|file| file.as_os_str() == "-") {
        return Err("standard input can only be one of the two documents".into());
    }
    // One that cannot be read ends the program. To go on without it could, for example, keep
    // a history the user does not want.
    let config = match args.no_config {
        true => Config::default(),
        false => Config::load(args.config.as_deref())?,
    };
    theme::choose(config.theme());
    icons::choose(config.icons);
    let settings = Settings {
        how: Reading {
            lines: args.lines,
            indent: args.indent.unwrap_or(config.indent).into(),
        },
        strict: args.strict || (config.strict && !args.no_strict),
        graph: config.visual == Visual::Graph,
        line_numbers: config.line_numbers,
        show_source: config.show_source,
        split: config.split,
        search: config.search.into(),
        align_budget: config.array_align_budget,
    };
    let keeps_history = config.history && !args.no_history;
    let file = History::default_file().filter(|_| keeps_history);
    let (mut history, problem) = match file.map(History::open) {
        None => (History::default(), None),
        Some(Ok(history)) => (history, None),
        // Go on without, and leave the file alone.
        Some(Err(error)) => (History::default(), Some(error)),
    };
    history.limits = config.limits();
    let mut app = App::new(settings, history);
    app::start(&mut app, &args.files)?;
    if let Some(error) = problem {
        app.fail(format!(
            "The history cannot be read and is not kept: {error}"
        ));
    }
    terminal::run(&mut app, config.mouse && !args.no_mouse)?;
    Ok(())
}
