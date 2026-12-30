//! Accounts table, header, and footer rendering helpers.

use super::transfer_modal::HELP_ACCOUNTS_TRANSFER;
use super::AccountsApp;
use crate::ui::widgets::{
    account_status_label, format_accounts_header, format_quota_cell_line, style_dimmed,
    style_header, style_selected, style_warning, HELP_ACCOUNTS_DEFAULT, HELP_ACCOUNTS_REFRESHING,
    HELP_ACCOUNTS_UPDATE,
};
use ratatui::{
    layout::{Constraint, Direction, Layout},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table},
    Frame,
};
use std::time::Instant;

/// Renders the Accounts header, table, and status footer.
pub fn render_accounts_layout(
    app: &mut AccountsApp,
    frame: &mut Frame,
    filtered_indices: &[usize],
) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(6),
            Constraint::Length(3),
        ])
        .split(frame.area());

    let active_acc = app
        .accounts
        .iter()
        .find(|a| a.is_active)
        .map(|a| a.email.as_str())
        .unwrap_or("None");

    let header = Paragraph::new(format_accounts_header(
        app.accounts.len(),
        active_acc,
        app.is_refreshing,
    ))
    .style(style_header())
    .block(Block::default().borders(Borders::ALL));
    frame.render_widget(header, chunks[0]);

    let rows = build_account_rows(app, filtered_indices);
    let table = Table::new(
        rows,
        [
            Constraint::Length(12),
            Constraint::Length(28),
            Constraint::Min(42),
            Constraint::Min(30),
        ],
    )
    .header(
        Row::new(vec![
            "Status",
            "Account Email",
            "Quota Metrics",
            "Next Refresh",
        ])
        .style(style_header()),
    )
    .block(Block::default().borders(Borders::ALL))
    .row_highlight_style(style_selected());
    frame.render_stateful_widget(table, chunks[1], &mut app.state);

    let (status_text, footer_style) = resolve_footer(app);
    let footer = Paragraph::new(status_text)
        .style(footer_style)
        .block(Block::default().borders(Borders::ALL));
    frame.render_widget(footer, chunks[2]);
}

fn build_account_rows<'a>(app: &AccountsApp, filtered_indices: &[usize]) -> Vec<Row<'a>> {
    if app.accounts.is_empty() {
        let (label, detail) = if app.is_refreshing {
            ("⏳ Loading accounts…", "Please wait")
        } else {
            ("No saved accounts.", "Press [n] to add one")
        };
        return vec![Row::new(vec![
            Cell::from(""),
            Cell::from(label),
            Cell::from(detail),
            Cell::from(""),
        ])];
    }

    let recommended = crate::account::select::select_best_account(
        &app.accounts,
        &crate::account::select::SelectCriteria::default(),
        chrono::Utc::now(),
    )
    .map(|s| s.email);

    filtered_indices
        .iter()
        .enumerate()
        .filter_map(|(table_idx, &idx)| app.accounts.get(idx).map(|acc| (table_idx, acc)))
        .map(|(table_idx, acc)| {
            let is_selected = app.state.selected() == Some(table_idx);
            let status_cell = Cell::from(account_status_label(acc.is_active));
            let email_cell = Cell::from(acc.email.clone());
            let quota_cell = Cell::from(format_quota_cell_line(acc.quota.as_ref(), is_selected));
            let mut reset_text =
                crate::quota::AccountQuotaInfo::format_next_reset(acc.quota.as_ref());
            if recommended.as_deref() == Some(acc.email.as_str()) {
                reset_text = format!("★ {reset_text}");
            }
            let reset_cell = Cell::from(reset_text);
            Row::new(vec![status_cell, email_cell, quota_cell, reset_cell])
        })
        .collect()
}

fn resolve_footer(app: &mut AccountsApp) -> (String, ratatui::style::Style) {
    if app.pending_update.is_some() {
        return (HELP_ACCOUNTS_UPDATE.to_string(), style_warning());
    }
    if app.pending_transfer.is_some() {
        return (HELP_ACCOUNTS_TRANSFER.to_string(), style_header());
    }
    if let Some((ref msg, show_until)) = app.cooldown_msg {
        if Instant::now() < show_until {
            return (msg.clone(), style_warning());
        }
        app.cooldown_msg = None;
        return (HELP_ACCOUNTS_DEFAULT.to_string(), style_dimmed());
    }
    if app.is_refreshing {
        return (HELP_ACCOUNTS_REFRESHING.to_string(), style_warning());
    }
    if app.searching {
        return (
            format!(
                " Search: {} (Press Enter to confirm, Esc to clear)",
                app.filter
            ),
            style_header(),
        );
    }
    (HELP_ACCOUNTS_DEFAULT.to_string(), style_dimmed())
}
