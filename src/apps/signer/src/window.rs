//! The helper's own window: the pairing code, then the document's name.

use std::io;
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

use crate::confirm::Confirm;
use crate::session::Session;

/// Confirmation that draws on this process's terminal, not in the browser.
pub struct WindowConfirm {
    pending: Mutex<Option<Ask>>,
}

struct Ask {
    document_name: String,
    reply: SyncSender<bool>,
}

impl WindowConfirm {
    /// An empty window, waiting for a sign request.
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            pending: Mutex::new(None),
        })
    }

    fn take_ask(&self) -> Option<Ask> {
        self.pending.lock().expect("the window lock").take()
    }

    fn put_back(&self, ask: Ask) {
        *self.pending.lock().expect("the window lock") = Some(ask);
    }
}

impl Confirm for WindowConfirm {
    fn confirm(&self, document_name: &str) -> bool {
        let (tx, rx) = mpsc::sync_channel(1);
        *self.pending.lock().expect("the window lock") = Some(Ask {
            document_name: document_name.to_string(),
            reply: tx,
        });
        rx.recv().unwrap_or(false)
    }
}

/// Draw until the person quits. Restores the terminal either way.
pub fn run(session: Arc<Session>, window: Arc<WindowConfirm>) -> io::Result<()> {
    let mut terminal = ratatui::init();
    let result = event_loop(&mut terminal, session, window);
    ratatui::restore();
    result
}

fn event_loop(
    terminal: &mut ratatui::DefaultTerminal,
    session: Arc<Session>,
    window: Arc<WindowConfirm>,
) -> io::Result<()> {
    let mut notice: Option<String> = None;
    loop {
        let pending = window.take_ask();
        terminal.draw(|frame| draw(frame, &session, pending.as_ref(), notice.as_deref()))?;
        if let Some(ask) = pending {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
                    KeyCode::Char('y') | KeyCode::Enter => {
                        let _ = ask.reply.send(true);
                        notice = Some("signed.".into());
                    }
                    KeyCode::Char('n') | KeyCode::Esc => {
                        let _ = ask.reply.send(false);
                        notice = Some("refused.".into());
                    }
                    KeyCode::Char('q') => {
                        let _ = ask.reply.send(false);
                        return Ok(());
                    }
                    _ => window.put_back(ask),
                },
                Event::Resize(_, _) => window.put_back(ask),
                _ => window.put_back(ask),
            }
            continue;
        }
        if !event::poll(Duration::from_millis(200))? {
            continue;
        }
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                if matches!(key.code, KeyCode::Char('q') | KeyCode::Esc) {
                    return Ok(());
                }
            }
            Event::Resize(_, _) => {}
            _ => {}
        }
    }
}

fn draw(frame: &mut ratatui::Frame, session: &Session, ask: Option<&Ask>, notice: Option<&str>) {
    let area = frame.area();
    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(3),
        Constraint::Length(2),
    ])
    .split(area);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " xlarge signer ",
            Style::new().add_modifier(Modifier::BOLD),
        )))
        .block(Block::new().borders(Borders::ALL)),
        chunks[0],
    );
    let body = if let Some(ask) = ask {
        format!(
            "Sign this document?\n\n{}\n\ny confirm    n refuse",
            ask.document_name
        )
    } else {
        pairing_body(session)
    };
    frame.render_widget(
        Paragraph::new(body)
            .wrap(Wrap { trim: false })
            .block(Block::new().borders(Borders::ALL)),
        chunks[1],
    );
    let footer = notice.unwrap_or("q quit");
    frame.render_widget(Paragraph::new(footer), chunks[2]);
}

/// What the window shows while waiting to pair, or after it has paired.
fn pairing_body(session: &Session) -> String {
    if let Some(code) = session.code() {
        let mut body = format!(
            "Pairing code: {code}\n\nA page on this computer types that code once.\nThen this window will show the document's name."
        );
        if let Some(why) = session.notice() {
            body.push_str("\n\n");
            body.push_str(why);
        }
        body
    } else {
        "Paired. Waiting for a document.\nWhen a page asks to sign, this window shows its name."
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_wrong_codes_show_a_new_code_and_say_why() {
        let session = Session::new();
        let first = session.code().expect("a code");
        for _ in 0..4 {
            let _ = session.pair("deadbeef");
        }
        let _ = session.pair("deadbeef");
        let body = pairing_body(&session);
        let second = session.code().expect("a new code");
        assert_ne!(second, first);
        assert!(body.contains(&format!("Pairing code: {second}")), "{body}");
        assert!(!body.contains(&first), "{body}");
        assert!(body.contains(crate::session::CODE_REPLACED), "{body}");
    }
}
