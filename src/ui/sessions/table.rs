//! Session list table rendering and detail preview pane.

use super::SessionsApp;
use crate::session::SessionInfo;
use crate::ui::widgets::{
    format_bytes, format_session_detail, format_sessions_header, style_dimmed, style_header,
    style_selected, style_warning, HELP_SESSIONS_CONFIRM, HELP_SESSIONS_DEFAULT,
    HELP_SESSIONS_LOADING_ALL, HELP_SESSIONS_LOADING_MORE, HELP_SESSIONS_REFRESHING,
    HELP_SESSIONS_SCANNING, HELP_SESSIONS_SEARCHING, TITLE_SESSION_DETAIL,
};
use ratatui::{
    layout::{Constraint, Direction, Layout},
    widgets::{Block, Borders, Paragraph, Row, Table, Wrap},
    Frame,
};

/// Renders the header banner and the scrollable session table into `chunks`.
pub fn render_table(
    app: &mut SessionsApp,
    frame: &mut Frame,
    chunks: &[ratatui::layout::Rect],
    filtered_indices: &[usize],
) {
    let mut title = format_sessions_header(filtered_indices.len(), &app.filter);
    let sort_label = if app.filter.trim().is_empty() {
        app.sort_mode.label().to_string()
    } else {
        format!("Relevance ({})", app.sort_mode.label())
    };
    title.push_str(&format!(" | Sort: {sort_label}"));
    let header = Paragraph::new(title)
        .style(style_header())
        .block(Block::default().borders(Borders::ALL));
    frame.render_widget(header, chunks[0]);

    let rows = build_rows(app, filtered_indices);

    let table = Table::new(
        rows,
        [
            Constraint::Length(10),
            Constraint::Length(14),
            Constraint::Length(18),
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Min(30),
        ],
    )
    .header(
        Row::new(vec![
            "CID",
            "Account",
            "Date/Time",
            "Size",
            "Lines",
            "Prompt Summary",
        ])
        .style(style_header()),
    )
    .block(Block::default().borders(Borders::ALL))
    .row_highlight_style(style_selected());

    frame.render_stateful_widget(table, chunks[1], &mut app.state);
}

/// Builds session rows, or a single status row while scanning or empty.
fn build_rows(app: &SessionsApp, filtered_indices: &[usize]) -> Vec<Row<'static>> {
    if filtered_indices.is_empty() {
        let message = if app.is_initial_loading() {
            "Scanning sessions..."
        } else if app.is_searching_transcripts() {
            "Searching inside conversations..."
        } else if app.is_loading_all() {
            "Loading all sessions for search..."
        } else if app.sessions().is_empty() {
            "No sessions found."
        } else {
            "No sessions match the current filter."
        };
        return vec![Row::new(vec![
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            message.to_string(),
        ])];
    }

    filtered_indices
        .iter()
        .filter_map(|&idx| app.sessions().get(idx))
        .map(row_for)
        .collect()
}

/// Builds a table row for a single session.
fn row_for(s: &SessionInfo) -> Row<'static> {
    Row::new(vec![
        s.short_cid.clone(),
        s.account.clone(),
        s.datetime.clone(),
        format_bytes(s.size_bytes),
        format!("{} lines", s.line_count),
        s.summary.clone(),
    ])
}

/// Renders the optional detail preview pane, returning the footer chunk index.
pub fn render_detail_pane(
    app: &SessionsApp,
    frame: &mut Frame,
    chunks: &[ratatui::layout::Rect],
    filtered_indices: &[usize],
) -> usize {
    if !app.show_detail {
        return 2;
    }
    let selected_session = app
        .state
        .selected()
        .and_then(|i| filtered_indices.get(i))
        .and_then(|&real_idx| app.sessions().get(real_idx));
    let detail_block = Paragraph::new(format_session_detail(selected_session))
        .wrap(Wrap { trim: false })
        .block(
            Block::default()
                .title(TITLE_SESSION_DETAIL)
                .borders(Borders::ALL)
                .border_style(style_warning()),
        );
    frame.render_widget(detail_block, chunks[2]);
    3
}

/// Computes the vertical layout split for the given detail-pane visibility.
pub fn layout_chunks(frame: &Frame, show_detail: bool) -> std::rc::Rc<[ratatui::layout::Rect]> {
    let constraints = if show_detail {
        vec![
            Constraint::Length(3),
            Constraint::Percentage(50),
            Constraint::Min(6),
            Constraint::Length(3),
        ]
    } else {
        vec![
            Constraint::Length(3),
            Constraint::Min(6),
            Constraint::Length(3),
        ]
    };
    Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(frame.area())
}

/// Renders the footer status bar for the current session view state.
pub fn render_footer(app: &SessionsApp, frame: &mut Frame, area: ratatui::layout::Rect) {
    let status = status_text(app);
    let style = if status_is_warning(app) && app.pending_switch.is_none() && !app.searching {
        style_warning()
    } else {
        style_dimmed()
    };
    let footer = Paragraph::new(status)
        .style(style)
        .block(Block::default().borders(Borders::ALL));
    frame.render_widget(footer, area);
}

/// Returns the footer status message for the current app state.
fn status_text(app: &SessionsApp) -> String {
    if app.pending_switch.is_some() {
        return HELP_SESSIONS_CONFIRM.to_string();
    }
    if app.searching {
        let suffix = if app.is_searching_transcripts() {
            " (searching conversations...)"
        } else if app.is_loading_all() {
            " (loading all sessions...)"
        } else {
            ""
        };
        return format!(
            " Search: {} (Press Enter to confirm, Esc to clear){suffix}",
            app.filter
        );
    }
    if app.is_initial_loading() {
        HELP_SESSIONS_SCANNING.to_string()
    } else if app.is_searching_transcripts() {
        HELP_SESSIONS_SEARCHING.to_string()
    } else if app.is_loading_all() {
        HELP_SESSIONS_LOADING_ALL.to_string()
    } else if app.is_refreshing() {
        HELP_SESSIONS_REFRESHING.to_string()
    } else if app.is_loading_more() {
        HELP_SESSIONS_LOADING_MORE.to_string()
    } else {
        HELP_SESSIONS_DEFAULT.to_string()
    }
}

/// Returns whether the footer should use warning styling for active background work.
fn status_is_warning(app: &SessionsApp) -> bool {
    app.is_initial_loading()
        || app.is_searching_transcripts()
        || app.is_loading_all()
        || app.is_refreshing()
        || app.is_loading_more()
}
