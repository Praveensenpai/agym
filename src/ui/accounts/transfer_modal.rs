//! In-TUI Export (push/file) and Import (pull/file) modal overlay.

use super::AccountsOutcome;
use crate::ui::widgets::{centered_rect, style_dimmed, style_header, style_warning};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    layout::{Constraint, Direction, Layout},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
    Frame,
};

/// Help text shown while the TUI export/import modal is active.
pub const HELP_ACCOUNTS_TRANSFER: &str =
    " Type user@host (SSH sync) or file path | [Enter] Go | [Esc] Cancel";

/// Whether the transfer modal exports/pushes or imports/pulls accounts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferMode {
    Export,
    Import,
}

impl TransferMode {
    pub fn title(self) -> &'static str {
        match self {
            Self::Export => " Export / Push Accounts ",
            Self::Import => " Import / Pull Accounts ",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Export => {
                "Destination: enter user@host for zero-password SSH push, or a file path (e.g. ~/accounts.agym) for an encrypted bundle."
            }
            Self::Import => {
                "Source: enter user@host for zero-password SSH pull, or a file path (e.g. ~/accounts.agym) for an encrypted bundle."
            }
        }
    }
}

/// Interactive text-input state for the export/import overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferModalState {
    pub mode: TransferMode,
    pub input: String,
    pub error: Option<String>,
}

impl TransferModalState {
    pub fn new(mode: TransferMode) -> Self {
        Self {
            mode,
            input: String::new(),
            error: None,
        }
    }
}

/// Action produced when the user submits or cancels the transfer modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferModalAction {
    Submit { mode: TransferMode, target: String },
    Cancel,
}

/// Returns `Some(host)` when `raw` represents an SSH target (`user@host` or `ssh:alias`).
pub fn parse_ssh_target(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if let Some(alias) = trimmed.strip_prefix("ssh:") {
        return (!alias.is_empty()).then_some(alias);
    }
    let looks_like_path =
        trimmed.starts_with(['/', '~', '.']) || trimmed.contains('/') || trimmed.contains('\\');
    if !looks_like_path && trimmed.contains('@') {
        return Some(trimmed);
    }
    None
}

/// Dispatches a key event when the transfer modal is active, updating `pending`.
pub(super) fn resolve_transfer_outcome(
    pending: &mut Option<TransferModalState>,
    key: KeyEvent,
) -> Option<AccountsOutcome> {
    let modal = pending.as_mut()?;
    match handle_transfer_key(modal, key)? {
        TransferModalAction::Cancel => {
            *pending = None;
            None
        }
        TransferModalAction::Submit {
            mode: TransferMode::Export,
            target,
        } => {
            *pending = None;
            Some(AccountsOutcome::ExportTransfer(target))
        }
        TransferModalAction::Submit {
            mode: TransferMode::Import,
            target,
        } => {
            *pending = None;
            Some(AccountsOutcome::ImportTransfer(target))
        }
    }
}

/// Processes keyboard input while the transfer modal is open.
pub fn handle_transfer_key(
    modal: &mut TransferModalState,
    key: KeyEvent,
) -> Option<TransferModalAction> {
    match key.code {
        KeyCode::Esc => Some(TransferModalAction::Cancel),
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            Some(TransferModalAction::Cancel)
        }
        KeyCode::Backspace => {
            modal.input.pop();
            modal.error = None;
            None
        }
        KeyCode::Enter => {
            let trimmed = modal.input.trim();
            if trimmed.is_empty() {
                modal.error = Some("Enter user@host or a file path.".to_string());
                return None;
            }
            Some(TransferModalAction::Submit {
                mode: modal.mode,
                target: trimmed.to_string(),
            })
        }
        KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            modal.input.push(c);
            modal.error = None;
            None
        }
        _ => None,
    }
}

/// Renders the centered export/import target input modal.
pub fn render_transfer_overlay(frame: &mut Frame, modal: &TransferModalState) {
    let area = centered_rect(72, 36, frame.area());
    frame.render_widget(Clear, area);

    let outer = Block::default()
        .title(modal.mode.title())
        .borders(Borders::ALL)
        .border_style(style_header());
    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(2),
            Constraint::Length(3),
            Constraint::Length(1),
        ])
        .split(inner);

    let desc = Paragraph::new(modal.mode.description())
        .wrap(Wrap { trim: true })
        .style(style_dimmed());
    frame.render_widget(desc, chunks[0]);

    let display_input = if modal.input.is_empty() {
        "neko@mochi  or  ~/agym-accounts.agym"
    } else {
        modal.input.as_str()
    };
    let input_style = if modal.input.is_empty() {
        style_dimmed()
    } else {
        style_header()
    };
    let input_box = Paragraph::new(display_input)
        .style(input_style)
        .block(Block::default().title(" Target ").borders(Borders::ALL));
    frame.render_widget(input_box, chunks[1]);

    let (hint_text, hint_style) = if let Some(ref err) = modal.error {
        (err.as_str(), style_warning())
    } else {
        (
            "Prefix with ssh: for an alias without '@' | [Enter] Go | [Esc] Cancel",
            style_dimmed(),
        )
    };
    frame.render_widget(Paragraph::new(hint_text).style(hint_style), chunks[2]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn test_parse_ssh_target() {
        assert_eq!(parse_ssh_target("neko@mochi"), Some("neko@mochi"));
        assert_eq!(parse_ssh_target("ssh:mochi"), Some("mochi"));
        assert_eq!(parse_ssh_target("~/accounts.agym"), None);
        assert_eq!(parse_ssh_target("/tmp/a@b.agym"), None);
        assert_eq!(parse_ssh_target("./backup.agym"), None);
        assert_eq!(parse_ssh_target("accounts.agym"), None);
    }

    #[test]
    fn test_transfer_modal_input_validation_and_submit() {
        let mut modal = TransferModalState::new(TransferMode::Export);
        assert_eq!(handle_transfer_key(&mut modal, key(KeyCode::Enter)), None);
        assert!(modal.error.is_some());

        for ch in "neko@mochi".chars() {
            handle_transfer_key(&mut modal, key(KeyCode::Char(ch)));
        }
        assert_eq!(
            handle_transfer_key(&mut modal, key(KeyCode::Enter)),
            Some(TransferModalAction::Submit {
                mode: TransferMode::Export,
                target: "neko@mochi".to_string(),
            })
        );
        assert_eq!(
            handle_transfer_key(&mut modal, key(KeyCode::Esc)),
            Some(TransferModalAction::Cancel)
        );
    }
}
