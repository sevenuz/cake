//! drawing the form: one screen of header, tree, card and key line

use super::*;

pub(super) fn step_color(step: usize) -> Color {
    let t = theme::t();
    let colors = [t.hint, t.heading, t.question, t.ok, t.doing, t.code];
    colors[step % colors.len()]
}

/// what one screen shows, top to bottom in a centered column
#[derive(Default)]
pub(super) struct Screen {
    pub(super) tree: Vec<Line<'static>>,
    pub(super) card_title: String,
    pub(super) card: Vec<Line<'static>>,
    pub(super) keys: Line<'static>,
    /// red error, or a neutral line like "saving"
    pub(super) note: Option<(String, bool)>,
    /// the help overlay: (keys, what), empty when closed
    pub(super) help: Vec<(String, String)>,
    /// lines pinned under the card text: options, always visible
    pub(super) choices: Vec<Line<'static>>,
    /// lines pinned at the bottom of the card: the text being typed
    pub(super) input: Vec<Line<'static>>,
    /// lines the card text is scrolled down (<c-d>, <c-u>)
    pub(super) scroll: u16,
    /// a card text line to keep visible (the table cursor)
    pub(super) focus: Option<usize>,
    /// tree modules: the tree line of the cursor; the tree fills the screen
    pub(super) tree_focus: Option<usize>,
    /// put the tree cursor in the middle of the view (zz)
    pub(super) center: bool,
    /// the card has the focus: its border in the hint color
    pub(super) card_active: bool,
    /// the terminal cursor, columns into the last input line
    pub(super) cursor: Option<usize>,
    /// the `:` line on the last row like vim: the line and the cursor column
    pub(super) cmdline: Option<(Line<'static>, usize)>,
    /// a text box over everything: (title, text so far, cursor in chars)
    pub(super) overlay: Option<(String, String, usize)>,
}

/// wrapped height of `lines` at `width`
pub(super) fn height(lines: &[Line], width: u16) -> u16 {
    let w = width.max(1) as usize;
    lines.iter().map(|l| l.width().max(1).div_ceil(w)).sum::<usize>() as u16
}

/// word wrap one line at `w` columns, the same way it is drawn; returns
/// the rows and the (row, column) of char `at` (the end: after the last char)
pub(super) fn wrap_line(line: &Line<'static>, w: usize, at: usize) -> (Vec<Line<'static>>, (usize, usize)) {
    let w = w.max(1);
    let chars: Vec<(char, Style)> = line.spans.iter().flat_map(|s| s.content.chars().map(move |c| (c, s.style))).collect();
    let cw = |c: char| Span::raw(c.to_string()).width();
    let mut rows: Vec<Vec<(char, Style)>> = vec![vec![]];
    let mut row_w = 0;
    let mut pos = (0, 0);
    for (i, &(c, st)) in chars.iter().enumerate() {
        let starts_word = c != ' ' && (i == 0 || chars[i - 1].0 == ' ');
        let word_w: usize = if starts_word { chars[i..].iter().take_while(|(c, _)| *c != ' ').map(|(c, _)| cw(*c)).sum() } else { 0 };
        if row_w > 0 && (row_w + cw(c) > w || (starts_word && word_w <= w && row_w + word_w > w)) {
            rows.push(vec![]);
            row_w = 0;
        }
        if i == at {
            pos = (rows.len() - 1, row_w);
        }
        rows.last_mut().unwrap().push((c, st));
        row_w += cw(c);
    }
    if at >= chars.len() {
        pos = if row_w >= w { (rows.len(), 0) } else { (rows.len() - 1, row_w) };
        if row_w >= w {
            rows.push(vec![]);
        }
    }
    let lines = rows
        .into_iter()
        .map(|r| Line::from(r.into_iter().map(|(c, st)| Span::styled(c.to_string(), st)).collect::<Vec<_>>()))
        .collect();
    (lines, pos)
}

pub(super) fn keys(parts: &[(&str, &str)]) -> Line<'static> {
    let mut spans = vec![];
    for (n, (k, what)) in parts.iter().enumerate() {
        if n > 0 {
            spans.push(Span::styled("  ", dim()));
        }
        spans.push(Span::styled(k.to_string(), Style::default().fg(theme::t().hint)));
        spans.push(Span::styled(format!(" {}", what), dim()));
    }
    Line::from(spans)
}

/// the focused pane: box border, tree cursor, scrollbar
pub(super) fn focus_style() -> Style {
    Style::default().fg(theme::t().bold).add_modifier(Modifier::BOLD)
}

/// a scrollbar at the right edge of `area` when `len` lines do not fit
/// (`view` shown, scrolled by `pos`); `active`: in the hint color
pub(super) fn scrollbar(f: &mut ratatui::Frame, area: Rect, len: u16, view: u16, pos: u16, active: bool) {
    if len <= view || area.height == 0 {
        return;
    }
    // only the thumb, a full block; the focused pane's in the focus color
    let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(None)
        .end_symbol(None)
        .track_symbol(None)
        .thumb_symbol(style::g().scroll_thumb)
        .thumb_style(if active { focus_style() } else { Style::default().fg(theme::t().hint) });
    let mut state = ScrollbarState::new((len - view) as usize).position(pos as usize).viewport_content_length(view as usize);
    f.render_stateful_widget(bar, area, &mut state);
}

/// below this column width the key line gets two rows
pub(super) const KEYS_TWO_ROWS_BELOW: u16 = 100;

/// the key line in at most `rows` rows of `width`: whole `key what`
/// groups per row; when they do not fit, groups before the last one
/// (`? keys`) are dropped from the end and `…` marks the cut
pub(super) fn fit_keys(line: &Line<'static>, width: u16, rows: usize) -> Vec<Line<'static>> {
    let w = width as usize;
    // groups: the spans between the two-space separators
    let mut groups: Vec<Vec<Span<'static>>> = vec![vec![]];
    for s in &line.spans {
        if s.content == "  " {
            groups.push(vec![]);
        } else {
            groups.last_mut().unwrap().push(s.clone());
        }
    }
    groups.retain(|g| !g.is_empty());
    let gw = |g: &[Span]| g.iter().map(Span::width).sum::<usize>();
    let layout = |gs: &[Vec<Span<'static>>]| -> Option<Vec<Line<'static>>> {
        let mut out: Vec<Vec<Span<'static>>> = vec![vec![]];
        let mut used = 0;
        for g in gs {
            let need = gw(g) + if used > 0 { 2 } else { 0 };
            if used > 0 && used + need > w {
                out.push(vec![]);
                used = 0;
            }
            let row = out.last_mut().unwrap();
            if used > 0 {
                row.push(Span::styled("  ", dim()));
                used += 2;
            }
            row.extend(g.iter().cloned());
            used += gw(g);
        }
        (out.len() <= rows).then(|| out.into_iter().map(Line::from).collect())
    };
    if let Some(l) = layout(&groups) {
        return l;
    }
    let ell = vec![Span::styled(style::g().ellipsis.to_string(), dim())];
    let last = groups.pop().unwrap_or_default();
    while !groups.is_empty() {
        groups.pop();
        let mut gs = groups.clone();
        gs.push(ell.clone());
        gs.push(last.clone());
        if let Some(l) = layout(&gs) {
            return l;
        }
    }
    vec![Line::from(last)]
}

/// step names (done ones ✓, the current one big in its color) and the
/// progress bar over all items
pub(super) fn header(names: &[Module], counts: &[usize], done: &[bool], step: usize, handled: usize, total: usize, width: u16) -> Vec<Line<'static>> {
        let g = style::g();
        let mut steps = vec![];
        for (n, m) in names.iter().enumerate() {
            let name = m.name();
            if n > 0 {
                steps.push(Span::styled(" · ", dim()));
            }
            // the count says where something waits; dump has none
            let count = counts.get(n).filter(|_| m.tree()).map_or(String::new(), |c| format!(" {}", c));
            // nothing left to decide there this run
            let count = if done.get(n) == Some(&true) { format!("{} {}", count, g.check) } else { count };
            steps.push(if n == step {
                Span::styled(format!("{}{}", name.to_uppercase(), count), bold().fg(step_color(n)))
            } else if counts.get(n) == Some(&0) && m.tree() {
                Span::styled(format!("{}{}", name, count), dim())
            } else {
                Span::styled(format!("{}{}", name, count), Style::default().fg(step_color(n)))
            });
        }
        // the tree alone: nothing to count
        if total == 0 && handled == 0 {
            return vec![Line::from(steps), Line::default()];
        }
        let count = format!(" {} / {}", handled, total);
        let bar_w = (width as usize).saturating_sub(count.len()).max(4);
        let full = (bar_w * handled.min(total)).checked_div(total).unwrap_or(0);
        let bar = vec![
            Span::styled(g.bar_full.repeat(full), Style::default().fg(step_color(step))),
            Span::styled(g.bar_empty.repeat(bar_w - full), dim()),
            Span::styled(count, dim()),
        ];
        vec![Line::from(steps), Line::from(bar)]
}

/// the column: the whole width minus a margin, at most `max` (0: no limit)
pub(super) fn column_width(area: u16, max: u16) -> u16 {
    let w = area.saturating_sub(2).max(area.min(20));
    if max == 0 { w } else { w.min(max) }
}

/// a screen into frame `f`: header box, tree, card (scrolling text,
/// pinned choices and input), keys, note, help
#[cfg(test)]
pub(super) fn paint(f: &mut ratatui::Frame, header_lines: &[Line<'static>], screen: &Screen, step: usize, max: u16) {
    paint_max(f, header_lines, screen, step, max);
}

/// tree rows kept while the box grows with an input
const TREE_MIN: u16 = 3;

thread_local! {
    /// the first tree row in view, kept between paints
    static TREE_TOP: std::cell::Cell<u16> = const { std::cell::Cell::new(0) };
}

/// paint, returns how far the card text can scroll
pub(super) fn paint_max(f: &mut ratatui::Frame, header_lines: &[Line<'static>], screen: &Screen, step: usize, max: u16) -> u16 {
    let g = style::g();
    let area = f.area();
    let width = column_width(area.width, max);
    let col = Rect { x: area.x + (area.width - width) / 2, y: area.y, width, height: area.height };
    let inner = width.saturating_sub(4);
    let body_h = height(&screen.card, inner);
    let choices_h = height(&screen.choices, inner);
    // the input line wrapped here, so text and cursor agree
    let mut input = screen.input.clone();
    let mut input_cursor = None;
    if let Some(last) = input.pop() {
        let (rows, (r, c)) = wrap_line(&last, inner as usize, screen.cursor.unwrap_or(usize::MAX));
        let above = height(&input, inner);
        input.extend(rows);
        input_cursor = screen.cursor.map(|_| (above as usize + r, c));
    }
    let input_h = height(&input, inner);
    let sep = u16::from(!screen.choices.is_empty() && body_h > 0);
    // tree screens always have the box, so nothing jumps
    let has_card = screen.tree_focus.is_some() || !screen.card_title.is_empty() || !screen.card.is_empty() || !screen.choices.is_empty() || !screen.input.is_empty();
    // narrow: two rows for the keys, always, so the box does not jump
    let keys_rows = if width < KEYS_TWO_ROWS_BELOW { 2 } else { 1 };
    let key_lines = fit_keys(&screen.keys, width, keys_rows);
    let keys_h = keys_rows as u16;
    let natural = if has_card { body_h + sep + choices_h + input_h + 2 } else { 0 };
    let (tree_h, tree_scroll, card_h) = match screen.tree_focus {
        // tree modules: the tree takes the room, a card at most half of it
        Some(focus) => {
            // fixed halves: the box never changes size while moving, its
            // text scrolls inside
            let avail = col.height.saturating_sub(4 + 1 + keys_h + 1);
            let len = screen.tree.len() as u16;
            let gap = u16::from(has_card);
            let mut card_h = if has_card { avail.saturating_sub(gap) / 2 } else { 0 };
            // while typing, the box grows with the text, the tree keeps
            // TREE_MIN rows, the box at least one input row; back to its
            // size when the input closes
            if !screen.input.is_empty() {
                let need = 2 + sep + choices_h + input_h;
                let grown = need.min(avail.saturating_sub(gap + TREE_MIN)).max(3 + sep + choices_h).min(avail.saturating_sub(gap));
                card_h = card_h.max(grown);
            }
            let tree_h = avail.saturating_sub(card_h + gap);
            // the view stays where it was (like vim) as long as the cursor
            // row and one line under it are in view; zz centers
            let prev = TREE_TOP.with(|t| t.get());
            let want = if screen.center { (focus as u16).saturating_sub(tree_h / 2) } else { prev };
            let low = (focus as u16 + 2).saturating_sub(tree_h);
            let high = (focus as u16).saturating_sub(1);
            let scroll = want.clamp(low, high.max(low)).min(len.saturating_sub(tree_h));
            TREE_TOP.with(|t| t.set(scroll));
            (tree_h, scroll, card_h)
        }
        None => {
            let tree_h = (screen.tree.len() as u16).min(col.height / 3);
            let fixed = 4 + 1 + tree_h + u16::from(tree_h > 0) + keys_h + 1;
            let avail = col.height.saturating_sub(fixed).max(4);
            (tree_h, 0, natural.min(avail))
        }
    };
    let [head, _, tree, _, card, keys_a, note_a, _] = Layout::vertical([
        Constraint::Length(4),
        Constraint::Length(1),
        Constraint::Length(tree_h),
        Constraint::Length(u16::from(tree_h > 0 && card_h > 0)),
        Constraint::Length(card_h),
        Constraint::Length(keys_h),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(col);
    let block = Block::default().borders(Borders::ALL).border_set(g.border).border_style(dim());
    f.render_widget(Paragraph::new(header_lines.to_vec()).block(block.clone().padding(Padding::horizontal(1))), head);
    f.render_widget(Paragraph::new(screen.tree.clone()).scroll((tree_scroll, 0)), tree);
    scrollbar(f, tree, screen.tree.len() as u16, tree_h, tree_scroll, !screen.card_active);
    // the input still too long: the rows up to the cursor, the first ones
    // scrolled off
    let room = card_h.saturating_sub(2 + sep + choices_h);
    let input_h = if input_h > room {
        let end = input_cursor.map_or(input.len(), |(r, _)| r + 1).max(room as usize).min(input.len());
        let start = end.saturating_sub(room as usize);
        input = input[start..end].to_vec();
        input_cursor = input_cursor.map(|(r, c)| (r.saturating_sub(start), c));
        room
    } else {
        input_h
    };
    // the text scrolls, choices and input stay
    let view = card_h.saturating_sub(2 + sep + choices_h + input_h);
    let max_scroll = body_h.saturating_sub(view);
    let scroll = match screen.focus {
        Some(line) => {
            let before = height(&screen.card[..line.min(screen.card.len())], inner);
            before.saturating_sub(view.saturating_sub(2)).min(max_scroll)
        }
        None => screen.scroll.min(max_scroll),
    };
    let title = Span::styled(format!(" {} ", screen.card_title), bold().fg(step_color(step)));
    let mut card_block = block.clone().padding(Padding::horizontal(1));
    if !screen.card_title.is_empty() {
        card_block = card_block.title(title);
    }
    // not while typing: the keys go to the input, the hint gave its row
    if max_scroll > 0 && screen.input.is_empty() {
        let more = match (scroll > 0, scroll < max_scroll) {
            (true, true) => " ↑↓ more <c-u> <c-d> ",
            (false, _) => " ↓ more <c-d> ",
            (true, false) => " ↑ <c-u> ",
        };
        card_block = card_block.title_bottom(Line::from(Span::styled(more, Style::default().fg(theme::t().hint))).right_aligned());
    }
    if screen.card_active {
        // the focused pane in the bold color, hard to miss
        card_block = card_block.border_style(focus_style()).title_style(focus_style());
    }
    let inside = card_block.inner(card);
    if card_h > 0 {
        f.render_widget(card_block, card);
    }
    let [body_a, _, choices_a, input_a] = Layout::vertical([
        Constraint::Length(view),
        Constraint::Length(sep),
        Constraint::Length(choices_h),
        Constraint::Length(input_h),
    ])
    .areas(inside);
    f.render_widget(Paragraph::new(Text::from(screen.card.clone())).wrap(Wrap { trim: false }).scroll((scroll, 0)), body_a);
    // on the box's right border, beside the text that scrolls
    let edge = Rect { x: card.right().saturating_sub(1), y: body_a.y, width: 1, height: body_a.height };
    scrollbar(f, edge, body_h, view, scroll, screen.card_active);
    f.render_widget(Paragraph::new(Text::from(screen.choices.clone())).wrap(Wrap { trim: false }), choices_a);
    f.render_widget(Paragraph::new(Text::from(input)).wrap(Wrap { trim: false }), input_a);
    if let Some((row, col)) = input_cursor {
        f.set_cursor_position((input_a.x + col as u16, (input_a.y + row as u16).min(input_a.bottom().saturating_sub(1))));
    }
    f.render_widget(Paragraph::new(key_lines), keys_a);
    if let Some((line, at)) = &screen.cmdline {
        // the terminal's last row, whatever the layout above
        let last = Rect { x: col.x, y: area.bottom().saturating_sub(1), width: col.width, height: 1 };
        f.render_widget(Clear, last);
        f.render_widget(Paragraph::new(line.clone()), last);
        f.set_cursor_position((last.x + *at as u16, last.y));
    } else if let Some((text, error)) = &screen.note {
        let s = if *error { Style::default().fg(theme::t().error) } else { dim() };
        f.render_widget(Paragraph::new(Span::styled(text.clone(), s)), note_a);
    }
    if let Some((title, text, at)) = &screen.overlay {
        let w = width.clamp(20, 64);
        let inner_w = w.saturating_sub(4).max(1) as usize;
        let (lines, (crow, ccol)) = wrap_line(&Line::from(text.clone()), inner_w, *at);
        let h = (lines.len() as u16 + 2).min(area.height);
        let pop = Rect { x: col.x + (width - w) / 2, y: area.y + area.height.saturating_sub(h) / 2, width: w, height: h };
        f.render_widget(Clear, pop);
        let b = block.clone().border_style(Style::default().fg(theme::t().hint)).title(Span::styled(format!(" {} ", title), bold())).padding(Padding::horizontal(1));
        let inside = b.inner(pop);
        f.render_widget(Paragraph::new(lines).block(b), pop);
        f.set_cursor_position((inside.x + ccol as u16, (inside.y + crow as u16).min(inside.bottom().saturating_sub(1))));
    }
    if !screen.help.is_empty() {
        let lines: Vec<Line> = screen
            .help
            .iter()
            .map(|(k, what)| {
                Line::from(vec![
                    Span::styled(format!("{:<18}", k), Style::default().fg(theme::t().hint)),
                    Span::raw(what.to_string()),
                ])
            })
            .collect();
        let h = (lines.len() as u16 + 2).min(area.height);
        let pop = Rect { x: col.x, y: area.y + (area.height - h) / 2, width, height: h };
        f.render_widget(Clear, pop);
        f.render_widget(
            Paragraph::new(lines).wrap(Wrap { trim: false }).block(block.title(Span::styled(" keys ", bold())).padding(Padding::horizontal(1))),
            pop,
        );
    }
    max_scroll
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(screen: &Screen, w: u16, h: u16) -> Vec<String> {
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        term.draw(|f| paint(f, &header(&[Module::News, Module::Inbox, Module::Answer], &[0, 2, 3], &[], 2, 2, 5, w - 8), screen, 2, 100)).unwrap();
        let buf = term.backend().buffer().clone();
        (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>().trim_end().to_string()).collect()
    }

    /// a dump screen typing `text`: the rows and the cursor
    fn typing(text: &str, h: u16) -> (Vec<String>, (u16, u16)) {
        let lead = "idea: ";
        let screen = Screen {
            tree: vec![Line::from("DUMP · p"), Line::from("dump: whatever is on your mind")],
            tree_focus: Some(1),
            card_title: "into the inbox".into(),
            card: vec![Line::from("one idea per line")],
            input: vec![Line::default(), Line::from(vec![Span::raw(lead), Span::raw(text.to_string())])],
            cursor: Some(lead.len() + text.chars().count()),
            ..Default::default()
        };
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, h)).unwrap();
        term.draw(|f| paint(f, &header(&[Module::Dump], &[0], &[], 0, 0, 1, 72), &screen, 0, 100)).unwrap();
        let buf = term.backend().buffer().clone();
        let rows = (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>().trim_end().to_string()).collect();
        let pos = term.get_cursor_position().unwrap();
        (rows, (pos.x, pos.y))
    }

    /// the column of `what` in `row`
    fn col(row: &str, what: &str) -> usize {
        row[..row.find(what).unwrap()].chars().count()
    }

    fn words(n: usize) -> String {
        (1..=n).map(|i| format!("word{}", i)).collect::<Vec<_>>().join(" ") + " END"
    }

    /// uyzuwn: a long idea stays readable, the box grows over the tree
    #[test]
    fn the_box_grows_with_the_text_typed() {
        let (rows, (x, y)) = typing(&words(40), 20);
        let end = rows.iter().position(|r| r.contains(" END")).expect("the last word in view");
        assert!(rows.iter().any(|r| r.contains("idea: word1 ")), "the start in view too: {:#?}", rows);
        assert_eq!(y as usize, end, "the cursor on the row of the last word");
        assert_eq!(x as usize, col(&rows[end], " END") + 4, "right after it");
        assert!(rows.iter().any(|r| r.contains("DUMP")), "the tree keeps its rows: {:#?}", rows);
        assert!(!rows.iter().any(|r| r.contains("more")), "no scroll marker while typing: {:#?}", rows);
    }

    /// too long for any box: the rows up to the cursor, the first ones
    /// scrolled off
    #[test]
    fn a_text_too_long_scrolls_to_the_cursor() {
        let (rows, (x, y)) = typing(&words(80), 14);
        let end = rows.iter().position(|r| r.contains(" END")).expect("the last word in view");
        assert_eq!((y as usize, x as usize), (end, col(&rows[end], " END") + 4), "{:#?}", rows);
        assert!(!rows.iter().any(|r| r.contains("idea: word1 ")), "the start scrolled off: {:#?}", rows);
        assert!(rows[end + 1].contains('╰'), "the cursor row is the box's last: {:#?}", rows);
    }

    /// tree modules: the tree fills the screen, the card under it, the
    /// cursor row stays in view (cargo test -- --nocapture prints it)
    #[test]
    fn tree_fills_the_screen_and_follows_the_cursor() {
        let tree: Vec<Line> = (0..40).map(|n| Line::from(format!("row {}", n))).collect();
        let screen = Screen {
            tree: tree.clone(),
            tree_focus: Some(2),
            card_title: "How keep the repo list? · cake".into(),
            card: vec![Line::from("The routine needs to know which repos.")],
            choices: vec![Line::from("› 1) by hand"), Line::from("  2) stores.json flag")],
            keys: keys(&[("<cr>", "answer")]),
            ..Default::default()
        };
        let lines = render(&screen, 60, 30);
        println!("{}", lines.join("\n"));
        let pos = |text: &str| lines.iter().position(|l| l.contains(text)).unwrap_or_else(|| panic!("{} missing", text));
        assert!(pos("ANSWER") < pos("row 0") && pos("row 0") < pos("by hand") && pos("by hand") < pos("answer"));
        assert!(!lines[pos("row 0")].contains('│'), "the tree has no box");
        let lines = render(&Screen { tree_focus: Some(35), ..screen }, 60, 30);
        assert!(lines.iter().any(|l| l.trim_start().starts_with("row 35")) && lines.iter().any(|l| l.trim_start().starts_with("row 36")), "cursor and the row under it in view");
        // no card: the box stays empty at its place, nothing jumps
        let with = render(&Screen { tree: tree.clone(), tree_focus: Some(0), card_title: "x".into(), ..Default::default() }, 60, 30);
        let without = render(&Screen { tree, tree_focus: Some(0), ..Default::default() }, 60, 30);
        let last_row = |ls: &[String]| ls.iter().rposition(|l| l.trim_start().starts_with("row ")).unwrap();
        assert_eq!(last_row(&with), last_row(&without), "same tree height with and without a card");
    }

    /// narrow panes: the key line takes two rows, whole groups per row,
    /// ? keys always at the end; too many groups are cut before it
    #[test]
    fn key_line_fits_narrow_panes_and_keeps_help() {
        style::init("unicode");
        let parts = [("n/p", "next prev"), ("t/N/dd", "task note drop"), ("w", "who"), ("P", "prio"), (":due", ""), ("o", "open"), ("a/A", "new"), ("tab", "details"), ("e", "edit"), ("h/l", "module"), ("?", "keys")];
        let line = keys(&parts);
        let wide = fit_keys(&line, 200, 1);
        assert_eq!(wide.len(), 1);
        let two = fit_keys(&line, 60, 2);
        assert_eq!(two.len(), 2);
        assert!(two.iter().all(|l| l.width() <= 60));
        assert!(two[1].to_string().ends_with("? keys"), "{}", two[1]);
        let cut = fit_keys(&line, 30, 2);
        assert!(cut.iter().all(|l| l.width() <= 30));
        let end = cut.last().unwrap().to_string();
        assert!(end.contains('…') && end.ends_with("? keys"), "{:?}", cut);
        for w in [60u16, 80] {
            let screen = Screen { tree: vec![Line::from("row")], tree_focus: Some(0), keys: line.clone(), ..Default::default() };
            let lines = render(&screen, w, 30);
            assert!(lines.iter().any(|l| l.trim_end().ends_with("? keys")), "{} columns: {:?}", w, lines);
        }
    }

    /// scrollbars only where the content is longer than the room
    #[test]
    fn scrollbars_only_on_overflow() {
        style::init("unicode");
        let thumb = style::g().scroll_thumb;
        let short = Screen { tree: vec![Line::from("row")], tree_focus: Some(0), card: vec![Line::from("text")], ..Default::default() };
        assert!(!render(&short, 60, 30).iter().any(|l| l.contains(thumb)));
        let tree: Vec<Line> = (0..40).map(|n| Line::from(format!("row {}", n))).collect();
        let long = Screen { tree, tree_focus: Some(0), card: (0..40).map(|n| Line::from(format!("text {}", n))).collect(), ..Default::default() };
        let lines = render(&long, 60, 30);
        let tree_row = lines.iter().position(|l| l.contains("row 0")).unwrap();
        let text_row = lines.iter().position(|l| l.contains("text 0")).unwrap();
        assert!(lines[tree_row..text_row].iter().any(|l| l.ends_with(thumb)), "tree bar: {:?}", lines);
        assert!(lines[text_row..].iter().any(|l| l.ends_with(thumb)), "box bar: {:?}", lines);
    }

    /// the box keeps half the screen whatever it shows
    #[test]
    fn box_height_is_fixed() {
        let tree: Vec<Line> = (0..5).map(|n| Line::from(format!("row {}", n))).collect();
        let box_rows = |card: Vec<Line<'static>>| {
            let screen = Screen { tree: tree.clone(), tree_focus: Some(0), card_title: "item".into(), card, ..Default::default() };
            let lines = render(&screen, 60, 30);
            let top = lines.iter().position(|l| l.contains("item")).unwrap();
            let bottom = lines.iter().rposition(|l| l.contains('╯')).unwrap();
            bottom - top
        };
        let short = box_rows(vec![Line::from("one line")]);
        let long = box_rows((0..40).map(|n| Line::from(format!("text {}", n))).collect());
        assert_eq!(short, long, "same height for one line and forty");
        // 30 rows: header 4, gap, two key rows at 60 columns, the note
        assert!(short >= 9, "about half of 30 rows: {}", short);
    }

    #[test]
    fn wrap_breaks_at_words_and_the_cursor_follows() {
        let text = |ls: &[Line]| ls.iter().map(|l| l.to_string()).collect::<Vec<_>>();
        let (ls, pos) = wrap_line(&Line::from("aaa bbb cc"), 8, usize::MAX);
        assert_eq!(text(&ls), ["aaa bbb ", "cc"]);
        assert_eq!(pos, (1, 2), "after the last char");
        let (ls, pos) = wrap_line(&Line::from("aaa bbbb"), 8, usize::MAX);
        assert_eq!(text(&ls), ["aaa bbbb", ""], "full row: cursor on the next");
        assert_eq!(pos, (1, 0));
        let (ls, pos) = wrap_line(&Line::from("x abcdefghijk"), 5, usize::MAX);
        assert_eq!(text(&ls), ["x abc", "defgh", "ijk"], "a long word is cut");
        assert_eq!(pos, (2, 3));
        let (ls, pos) = wrap_line(&Line::from(vec![Span::raw("> "), Span::raw("hint text")]), 6, 2);
        assert_eq!(text(&ls), ["> hint", " text"]);
        assert_eq!(pos, (0, 2), "cursor before the hint");
    }

    #[test]
    fn command_line_is_one_line_with_the_cursor_after_the_text() {
        let screen = Screen {
            card_title: "sort".into(),
            card: vec![Line::from("a row")],
            cmdline: Some((Line::from(vec![Span::raw(":"), Span::raw("prio 2")]), ":prio 2".len())),
            ..Default::default()
        };
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(60, 20)).unwrap();
        let names = [Module::Inbox];
        term.draw(|f| paint(f, &header(&names, &[1], &[], 0, 0, 1, 52), &screen, 0, 100)).unwrap();
        let buf = term.backend().buffer().clone();
        let row = (0..buf.area.height)
            .find(|y| (0..buf.area.width).map(|x| buf[(x, *y)].symbol().to_string()).collect::<String>().contains(":prio 2"))
            .expect("one line with :prio 2");
        let line: String = (0..buf.area.width).map(|x| buf[(x, row)].symbol().to_string()).collect();
        let start = line[..line.find(":prio 2").unwrap()].chars().count() as u16;
        let pos = term.get_cursor_position().unwrap();
        assert_eq!((pos.x, pos.y), (start + 7, row), "cursor right after the text");
        assert_eq!(row, 19, "on the last row like vim");
    }
}
