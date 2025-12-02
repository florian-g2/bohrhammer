use crate::metrics::{Metrics, MetricsDisplay};
use anyhow::Error;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::ctrlc::CANCELLATION_TOKEN;
use ratatui::crossterm::event;
use ratatui::crossterm::event::{Event, KeyCode, KeyEventKind};
use ratatui::layout::Constraint::Length;
use ratatui::layout::Alignment;
use ratatui::widgets::{BorderType, Borders, Padding};
use ratatui::{
    layout::Layout,
    style::Stylize,
    text::Line,
    widgets::{Block, Paragraph},
    Frame,
};

pub fn run_tui(
    terminal: &mut ratatui::DefaultTerminal,
    metrics: Arc<Metrics>,
) -> Result<(), Error> {

    let tick_interval = Duration::from_millis(250);
    let mut last_tick_instant = Instant::now();

    loop {
        if CANCELLATION_TOKEN.is_cancelled() && metrics.workers_total.load(Ordering::Relaxed) == 0 {
            return Ok(());
        }
        
        let metrics_display = MetricsDisplay::from(&metrics)?;
        terminal.draw(|frame| draw_ui(frame, &metrics_display))?;

        let poll_timeout = tick_interval
            .saturating_sub(last_tick_instant.elapsed());

        if event::poll(poll_timeout)? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    match key.code {
                        KeyCode::Char('q') | KeyCode::Esc => CANCELLATION_TOKEN.cancel(),
                        _ => {}
                    }
                }
            }
        }

        if last_tick_instant.elapsed() >= tick_interval {
            last_tick_instant = Instant::now();
        }
    }
}

fn draw_ui(frame: &mut Frame, metrics: &MetricsDisplay) {
    let outer_area = frame.area();

    let main_block = Block::default()
        .border_type(BorderType::Rounded)
        .borders(Borders::ALL)
        .padding(Padding::horizontal(2));

    // Compute inner area before render
    let inner_area = main_block.inner(outer_area);
    frame.render_widget(main_block, outer_area);

    let [header_area, performance_area, metrics_area, debug_area] =
        Layout::vertical([
            Length(4),
            Length(5),
            Length(7),
            Length(9)
        ]).areas(inner_area);

    let title = "Bohrhammer".bold().into_centered_line();
    let subtitle = "Midnight Scavenger Hunt Orchestrator"
        .italic()
        .into_centered_line();

    let header_block = Block::default()
        .padding(Padding::proportional(1));

    let header_paragraph = Paragraph::new(vec![
        title,
        subtitle
    ]).block(header_block);

    frame.render_widget(header_paragraph, header_area);


    let performance_block = Block::default()
        .title(" Performance ")
        .title_alignment(Alignment::Left)
        .padding(Padding::horizontal(2));

    let performance_paragraph = Paragraph::new(vec![
        Line::from(format!("Hash Rate: {}", metrics.hash_rate)),
        Line::from(format!("Solutions per Hour: {}", metrics.solutions_per_hour)),
        Line::from(format!("Solutions Found: {}", metrics.solutions_found)),
    ]).block(performance_block);

    frame.render_widget(performance_paragraph, performance_area);

    let metrics_block = Block::default()
        .title(" Metrics ")
        .title_alignment(Alignment::Left)
        .padding(Padding::horizontal(2));

    let metrics_paragraph = Paragraph::new(vec![
        Line::from(format!("Current Challenge: {}", metrics.challenge_id)),
        Line::from(format!("Difficulty: {}", metrics.challenge_difficulty)),
        Line::from(format!("Workers: {} (Idle: {}, Mining: {})", metrics.workers_total, metrics.workers_idle, metrics.workers_mining)),
        Line::from(format!("Addresses Registered: {}", metrics.addresses_registered)),
        Line::from(format!("Addresses Consumed: {}", metrics.addresses_consumed)),
    ]).block(metrics_block);

    frame.render_widget(metrics_paragraph, metrics_area);

    let debug_block = Block::default()
        .title(" Debug ")
        .title_alignment(Alignment::Left)
        .padding(Padding::horizontal(2));

    let debug_paragraph = Paragraph::new(vec![
        Line::from(format!("Session Start: {}", metrics.session_start)),
        Line::from(format!("Service Status: {}", metrics.service_status)),
        Line::from(format!("Service Disruptions: {}", metrics.service_disruptions)),
        Line::from(format!("Solutions Rejected: {}", metrics.solutions_rejected_session)),
        Line::from(format!("Rate Limited: {}", metrics.rate_limited)),
        Line::from(format!("Current Request: {}", metrics.request_start)),
        Line::from(format!("Last Server Response: {}", metrics.request_last_message)),
        Line::from(format!("Shutting Down: {}", metrics.is_shutting_down)),
    ]).block(debug_block);

    frame.render_widget(debug_paragraph, debug_area);
}