use crate::config::Config;
use crate::markdown;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crate::item::Item;
use crate::store::Store;
use crate::{style, theme};
use ratatui::style::Style;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Paragraph, Wrap};
use std::error::Error;
use std::io::IsTerminal;

/// full screen pager: j/k or arrows scroll, J/K or PageUp/Down by page,
/// g/G top/bottom, any other key quits
fn scroll_view(render: &dyn Fn(u16) -> Vec<Line<'static>>) -> Result<(), Box<dyn Error>> {
    let mut terminal = ratatui::init();
    let mut offset: u16 = 0;
    let result = (|| -> Result<(), Box<dyn Error>> {
        loop {
            let area = terminal.size()?;
            let lines = render(area.width);
            let w = area.width.max(1) as usize;
            let total = lines.iter().map(|l| l.width().max(1).div_ceil(w)).sum::<usize>() as u16;
            let paragraph = Paragraph::new(Text::from(lines)).wrap(Wrap { trim: false });
            let max = total.saturating_sub(area.height);
            offset = offset.min(max);
            terminal.draw(|f| f.render_widget(paragraph.scroll((offset, 0)), f.area()))?;
            let page = area.height.saturating_sub(1).max(1);
            match event::read()? {
                Event::Key(k) if k.kind == KeyEventKind::Press => match k.code {
                    KeyCode::Down | KeyCode::Char('j') => offset = offset.saturating_add(1),
                    KeyCode::Up | KeyCode::Char('k') => offset = offset.saturating_sub(1),
                    KeyCode::PageDown | KeyCode::Char('J') | KeyCode::Char(' ') => offset = offset.saturating_add(page),
                    KeyCode::PageUp | KeyCode::Char('K') => offset = offset.saturating_sub(page),
                    KeyCode::Char('g') | KeyCode::Home => offset = 0,
                    KeyCode::Char('G') | KeyCode::End => offset = max,
                    _ => return Ok(()),
                },
                _ => (),
            }
        }
    })();
    ratatui::restore();
    result
}

/// renders markdown, silent in `--json` mode; long text in a pager
pub fn print(config: &Config, text: String) -> Result<(), Box<dyn Error>> {
    out(config, &text, &|w| markdown::render(&text, w))
}

/// items with their header and body (several split by a rule), the id
/// marked as in `ls`; pipes get `print_long`
pub fn print_items(config: &Config, store: &Store, ids: &[String]) -> Result<(), Box<dyn Error>> {
    let items: Vec<&Item> = ids.iter().filter_map(|id| store.get_item(id)).collect();
    let text = match items.as_slice() {
        [one] => one.print_long(),
        many => many.iter().map(|i| i.to_string()).collect::<Vec<_>>().join("\n---\n"),
    };
    let short = store.short_ids();
    let render = |w: u16| {
        let mut lines = vec![];
        for (n, i) in items.iter().enumerate() {
            if n > 0 {
                lines.push(Line::default());
                lines.extend(markdown::render("---", w));
            }
            lines.push(header(i, short.get(i.id()).map_or(i.id().as_str(), |s| s.as_str())));
            lines.push(Line::default());
            lines.extend(markdown::render(i.content(), w));
        }
        lines
    };
    out(config, &text, &render)
}

/// the header line: the id marked, the rest dim
fn header(item: &Item, short: &str) -> Line<'static> {
    let t = theme::t();
    let mut spans = theme::id_spans(item.id(), short);
    let sep = style::g().sep;
    spans.push(Span::styled(format!("{}{}", sep, item.meta().join(sep)), Style::default().fg(t.dim)));
    Line::from(spans)
}

/// `text` as is to pipes and files, `render`ed to a terminal: in the
/// pager when longer than the threshold; nothing in `--json` mode
fn out(config: &Config, text: &str, render: &dyn Fn(u16) -> Vec<Line<'static>>) -> Result<(), Box<dyn Error>> {
    if crate::out::json() {
        return Ok(());
    }
    // the scroll view needs a terminal
    if !std::io::stdout().is_terminal() {
        print!("{}", text);
        return Ok(());
    }
    if config.scrollview_threshold > -1 && text.lines().count() > config.scrollview_threshold.try_into()? {
        return scroll_view(render);
    }
    let width = ratatui::crossterm::terminal::size().map_or(80, |(w, _)| w);
    for line in render(width) {
        println!("{}", markdown::ansi(&line));
    }
    Ok(())
}
