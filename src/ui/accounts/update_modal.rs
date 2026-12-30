//! In-TUI update availability notification overlay and button bar.

use super::AccountsOutcome;
use crate::ui::widgets::{
    centered_rect, cycle_button_focus, format_three_button_bar, style_warning,
};
use crate::update::{current_version, mark_ignored_forever, ReleaseInfo};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout},
    style::Color,
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
    Frame,
};

const TITLE_UPDATE_MODAL: &str = " 🚀 New Update Available ";

/// UI state for the background-triggered release update prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateModalState {
    /// Release discovered by the 24-hour background check.
    pub release: ReleaseInfo,
    /// Focused button index (`0` = Yes, `1` = No, `2` = Ignore (Forever)).
    pub focused: usize,
}

/// Outcome produced when the user activates a choice on the update modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateModalAction {
    /// Exit TUI and update the binary to `ReleaseInfo`.
    PerformUpdate(ReleaseInfo),
    /// Dismiss the prompt for now (still respects the 24-hour check window).
    Dismiss,
    /// Permanently suppress future TUI update popups.
    IgnoreForever,
}

/// Dispatches a key event when the update modal is active, updating `pending`.
pub(super) fn resolve_update_outcome(
    pending: &mut Option<UpdateModalState>,
    key: KeyEvent,
) -> Option<AccountsOutcome> {
    let modal = pending.as_mut()?;
    match handle_update_key(modal, key)? {
        UpdateModalAction::PerformUpdate(release) => {
            *pending = None;
            Some(AccountsOutcome::PerformUpdate(release))
        }
        UpdateModalAction::Dismiss => {
            *pending = None;
            None
        }
        UpdateModalAction::IgnoreForever => {
            *pending = None;
            let _ = mark_ignored_forever();
            None
        }
    }
}

/// Processes keyboard input while the update modal is open.
pub fn handle_update_key(modal: &mut UpdateModalState, key: KeyEvent) -> Option<UpdateModalAction> {
    match key.code {
        KeyCode::Left | KeyCode::BackTab | KeyCode::Char('h') => {
            modal.focused = cycle_button_focus(modal.focused, false);
            None
        }
        KeyCode::Right | KeyCode::Tab | KeyCode::Char('l') => {
            modal.focused = cycle_button_focus(modal.focused, true);
            None
        }
        KeyCode::Char('y') | KeyCode::Char('Y') => {
            Some(UpdateModalAction::PerformUpdate(modal.release.clone()))
        }
        KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => Some(UpdateModalAction::Dismiss),
        KeyCode::Char('i') | KeyCode::Char('I') => Some(UpdateModalAction::IgnoreForever),
        KeyCode::Enter => match modal.focused {
            0 => Some(UpdateModalAction::PerformUpdate(modal.release.clone())),
            1 => Some(UpdateModalAction::Dismiss),
            _ => Some(UpdateModalAction::IgnoreForever),
        },
        _ => None,
    }
}

/// Renders the centered update prompt modal with `Yes` / `No` / `Ignore (Forever)` buttons.
pub fn render_update_overlay(frame: &mut Frame, modal: &UpdateModalState) {
    let body = format!(
        "A new version of agym is available!\n\nCurrent version: v{}\nLatest version:  v{}\n\nDo you want to update now?",
        current_version(),
        modal.release.version
    );
    let buttons = format_three_button_bar(
        [
            ("Yes", Color::Green),
            ("No", Color::Cyan),
            ("Ignore (Forever)", Color::Red),
        ],
        modal.focused,
    );

    let area = centered_rect(68, 42, frame.area());
    frame.render_widget(Clear, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(3), Constraint::Length(3)])
        .split(area);

    let overlay = Paragraph::new(body)
        .wrap(Wrap { trim: false })
        .style(style_warning())
        .block(
            Block::default()
                .title(TITLE_UPDATE_MODAL)
                .borders(Borders::ALL)
                .border_style(style_warning()),
        );
    frame.render_widget(overlay, chunks[0]);

    let button_bar = Paragraph::new(buttons)
        .alignment(Alignment::Center)
        .block(Block::default().borders(Borders::TOP));
    frame.render_widget(button_bar, chunks[1]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;

    fn sample_modal() -> UpdateModalState {
        UpdateModalState {
            release: ReleaseInfo {
                version: "9.9.9".to_string(),
                tag_name: "v9.9.9".to_string(),
                download_url: "https://example.com/agym.tar.gz".to_string(),
            },
            focused: 0,
        }
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn test_update_modal_navigation_and_actions() {
        let mut modal = sample_modal();
        assert_eq!(handle_update_key(&mut modal, key(KeyCode::Tab)), None);
        assert_eq!(modal.focused, 1);
        assert_eq!(
            handle_update_key(&mut modal, key(KeyCode::Enter)),
            Some(UpdateModalAction::Dismiss)
        );

        assert_eq!(handle_update_key(&mut modal, key(KeyCode::Right)), None);
        assert_eq!(modal.focused, 2);
        assert_eq!(
            handle_update_key(&mut modal, key(KeyCode::Enter)),
            Some(UpdateModalAction::IgnoreForever)
        );

        assert_eq!(
            handle_update_key(&mut modal, key(KeyCode::Char('y'))),
            Some(UpdateModalAction::PerformUpdate(modal.release.clone()))
        );
        assert_eq!(
            handle_update_key(&mut modal, key(KeyCode::Char('i'))),
            Some(UpdateModalAction::IgnoreForever)
        );
        assert_eq!(
            handle_update_key(&mut modal, key(KeyCode::Esc)),
            Some(UpdateModalAction::Dismiss)
        );
    }
}
