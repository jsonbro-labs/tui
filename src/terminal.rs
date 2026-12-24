//! The event loop, and what reaches outside the app: the clipboard and the editor.

use crate::app::{App, Effect};
use crate::{theme, ui};
use arboard::Clipboard;
use crossterm::clipboard::CopyToClipboard;
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyEventKind,
};
use crossterm::execute;
use ratatui::DefaultTerminal;
use ratatui::style::{Color, Style};
use std::io::{self, Read, Write, stdout};
use std::process::{Command, Stdio};

pub fn run(app: &mut App, mouse: bool) -> io::Result<()> {
    let mut terminal = enter(mouse)?;
    let mut outside = Outside {
        clipboard: None,
        mouse,
    };
    let result = outside.serve(app, &mut terminal);
    leave();
    result
}

fn enter(mouse: bool) -> io::Result<DefaultTerminal> {
    // This also restores the terminal after a panic, but knows nothing of the rest.
    let terminal = ratatui::try_init()?;
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(stdout(), DisableMouseCapture, DisableBracketedPaste);
        hook(info);
    }));
    execute!(stdout(), EnableBracketedPaste)?;
    if mouse {
        execute!(stdout(), EnableMouseCapture)?;
    }
    Ok(terminal)
}

fn leave() {
    let _ = execute!(stdout(), DisableMouseCapture, DisableBracketedPaste);
    ratatui::restore();
}

struct Outside {
    /// Kept, because on some systems the text is gone with it.
    clipboard: Option<Clipboard>,
    mouse: bool,
}

impl Outside {
    fn serve(&mut self, app: &mut App, terminal: &mut DefaultTerminal) -> io::Result<()> {
        loop {
            terminal.draw(|frame| {
                ui::draw(app, frame);
                if !theme::has_colors() {
                    // The backend leaves colors out itself, but loses bold and the like then.
                    let plain = Style::new().fg(Color::Reset).bg(Color::Reset);
                    let area = frame.area();
                    frame.buffer_mut().set_style(area, plain);
                }
            })?;
            match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Release => app.key(key),
                Event::Paste(text) => app.paste(&text),
                Event::Mouse(event) => app.mouse(event),
                // Anything else, such as a resize, only needs the next draw.
                _ => {}
            }
            for effect in app.effects() {
                match effect {
                    Effect::Quit => return Ok(()),
                    Effect::Copy(text, what) => match self.copy(text) {
                        Ok(()) => app.say(format!("{what} copied")),
                        Err(error) => app.fail(format!("Cannot copy: {error}")),
                    },
                    Effect::Paste => match self.paste() {
                        Ok(text) => app.paste(&text),
                        Err(error) => app.fail(format!("Cannot read the clipboard: {error}")),
                    },
                    Effect::Edit(text, target) => {
                        leave();
                        let edited = edit(&text);
                        *terminal = enter(self.mouse)?;
                        match edited {
                            Ok(edited) if edited == text => app.say("Nothing was changed"),
                            Ok(edited) => app.edited(&edited, target),
                            Err(error) => app.fail(format!("Cannot edit: {error}")),
                        }
                    }
                }
            }
        }
    }

    fn system_clipboard(&mut self) -> Result<&mut Clipboard, arboard::Error> {
        if self.clipboard.is_none() {
            self.clipboard = Some(Clipboard::new()?);
        }
        self.clipboard
            .as_mut()
            .ok_or(arboard::Error::ContentNotAvailable)
    }

    fn copy(&mut self, text: String) -> io::Result<()> {
        // On another machine the clipboard is not the user's, but their terminal has it.
        let is_remote = std::env::var_os("SSH_CONNECTION").is_some();
        if !is_remote && let Ok(clipboard) = self.system_clipboard() {
            return clipboard.set_text(text).map_err(io::Error::other);
        }
        execute!(stdout(), CopyToClipboard::to_clipboard_from(text))
    }

    fn paste(&mut self) -> Result<String, String> {
        if std::env::var_os("SSH_CONNECTION").is_some() {
            return Err("use the terminal's own paste over SSH".into());
        }
        let text = self.system_clipboard().and_then(Clipboard::get_text);
        text.map_err(|error| match error {
            arboard::Error::ContentNotAvailable => "it holds no text".into(),
            error => error.to_string(),
        })
    }
}

/// Let the user change text in their own editor.
fn edit(text: &str) -> io::Result<String> {
    // Only this user can read the file, and it is removed when done.
    let mut file = tempfile::Builder::new()
        .prefix("jsonbro-")
        .suffix(".json")
        .tempfile()?;
    file.write_all(text.as_bytes())?;
    let path = file.into_temp_path();

    let named = ["VISUAL", "EDITOR"].into_iter();
    let editor = named
        .filter_map(|name| std::env::var(name).ok())
        .find(|editor| !editor.trim().is_empty())
        .unwrap_or_else(|| if cfg!(windows) { "notepad" } else { "vi" }.into());
    // These hold a command with arguments, such as `code --wait`.
    let mut words = editor.split_whitespace();
    let mut command = Command::new(words.next().unwrap_or("vi"));
    command.args(words).arg(&path);
    #[cfg(unix)]
    if !io::IsTerminal::is_terminal(&io::stdin()) {
        // Standard input was the document.
        command.stdin(Stdio::from(std::fs::File::open("/dev/tty")?));
    }
    #[cfg(not(unix))]
    command.stdin(Stdio::inherit());
    let status = command
        .status()
        .map_err(|error| io::Error::new(error.kind(), format!("{editor}: {error}")))?;
    if !status.success() {
        return Err(io::Error::other(format!("{editor} ended with {status}")));
    }
    // Opened by its path again, because an editor may have replaced the file.
    let mut edited = Vec::new();
    std::fs::File::open(&path)?.read_to_end(&mut edited)?;
    Ok(String::from_utf8_lossy(&edited).into_owned())
}
