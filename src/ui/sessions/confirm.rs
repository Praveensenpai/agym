//! Account-switch confirmation overlay rendering.
//!
//! Draws the centered modal that shows the owning account, its remaining quota,
//! and the colored `Switch` / `Copy & continue` / `Cancel` button bar.

use super::{ConfirmState, SessionsApp, SessionsOutcome};
use crate::account::cached_quota_for_account;
use crate::session::SessionInfo;
use crate::ui::widgets::{
    centered_rect, cycle_button_focus, format_resume_buttons, format_resume_prompt, style_warning,
    RESUME_BUTTON_COUNT, TITLE_SESSION_CONFIRM,
};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
    Frame,
};

impl SessionsApp {
    /// Handles keys while the switch confirmation overlay is visible.
    pub(super) fn handle_confirm_key(&mut self, key: KeyEvent) -> Option<SessionsOutcome> {
        match key.code {
            KeyCode::Char('s') | KeyCode::Char('S') => {
                self.set_confirm_focus(0);
                self.confirm_activate()
            }
            KeyCode::Char('c') | KeyCode::Char('C') => {
                self.set_confirm_focus(1);
                self.confirm_activate()
            }
            KeyCode::Enter => self.confirm_activate(),
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                self.pending_switch = None;
                None
            }
            KeyCode::Left | KeyCode::BackTab => {
                self.cycle_confirm_focus(false);
                None
            }
            KeyCode::Right | KeyCode::Tab => {
                self.cycle_confirm_focus(true);
                None
            }
            _ => None,
        }
    }

    /// Activates the focused confirmation button, producing the matching outcome.
    fn confirm_activate(&mut self) -> Option<SessionsOutcome> {
        let state = self.pending_switch.take()?;
        let session = self.sessions().get(state.session_idx)?;
        let account = session.account.clone();
        let cid = session.cid.clone();
        match state.focused {
            0 => Some(SessionsOutcome::SwitchAndResume { account, cid }),
            1 => Some(SessionsOutcome::CopyAndResume { account, cid }),
            _ => None,
        }
    }

    /// Sets the focused button index, clamped to the valid range.
    fn set_confirm_focus(&mut self, index: usize) {
        if let Some(state) = self.pending_switch.as_mut() {
            state.focused = index.min(RESUME_BUTTON_COUNT - 1);
        }
    }

    /// Moves the overlay focus forward or backward with wrap-around.
    fn cycle_confirm_focus(&mut self, forward: bool) {
        if let Some(state) = self.pending_switch.as_mut() {
            state.focused = cycle_button_focus(state.focused, forward);
        }
    }
}

/// Renders the centered confirmation overlay for the given session and button focus.
pub fn render_confirm_overlay(
    frame: &mut Frame,
    session: &SessionInfo,
    active_account: &str,
    state: &ConfirmState,
) {
    let quota = cached_quota_for_account(&session.account);

    let body = format_resume_prompt(session, active_account, quota.as_ref());
    let buttons = format_resume_buttons(state.focused);
    let area = centered_rect(70, 50, frame.area());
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
                .title(TITLE_SESSION_CONFIRM)
                .borders(Borders::ALL)
                .border_style(style_warning()),
        );
    frame.render_widget(overlay, chunks[0]);

    let button_bar = Paragraph::new(buttons)
        .alignment(Alignment::Center)
        .block(Block::default().borders(Borders::TOP));
    frame.render_widget(button_bar, chunks[1]);
}
