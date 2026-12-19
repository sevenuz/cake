//! the pie: time, a sum or done items per store, or per item of a store, deeper with <cr>

use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Measure {
    Time,
    /// the n-th shown sum (config stats.show)
    Sum(usize),
    Done,
}

impl Measure {
    fn next(self) -> Measure {
        let n = stats::shown().len();
        match self {
            Measure::Time if n > 0 => Measure::Sum(0),
            Measure::Time => Measure::Done,
            Measure::Sum(i) if i + 1 < n => Measure::Sum(i + 1),
            Measure::Sum(_) => Measure::Done,
            Measure::Done => Measure::Time,
        }
    }

    fn name(self) -> String {
        match self {
            Measure::Time => "time".into(),
            Measure::Sum(i) => stats::shown().get(i).cloned().unwrap_or_default(),
            Measure::Done => "done".into(),
        }
    }

    fn of(self, n: &stats::Numbers) -> f64 {
        match self {
            Measure::Time => (n.you + n.agents) as f64,
            Measure::Sum(_) => n.sum(&self.name()),
            Measure::Done => n.done as f64,
        }
    }

    fn show(self, v: f64) -> String {
        match self {
            Measure::Time => hm(v as i64),
            Measure::Sum(_) => stats::human(v),
            Measure::Done => format!("{}", v as u64),
        }
    }
}

/// slice colors, from the theme
pub(super) fn palette() -> Vec<ratatui::style::Color> {
    let t = theme::t();
    vec![t.hint, t.mine, t.ok, t.code, t.bold, t.tag, t.error, t.heading]
}

pub(super) fn paint_pie(f: &mut ratatui::Frame, area: Rect, srcs: &[Loaded], o: &Pie) {
    use ratatui::widgets::canvas::{Canvas, Points};
    let slices = o.slices(srcs);
    let total: f64 = slices.iter().map(|(_, v)| v).sum();
    let what = match o.zoom {
        None => "stores".to_string(),
        Some(n) => std::iter::once(&srcs[n].name).chain(&o.open).cloned().collect::<Vec<_>>().join(" › "),
    };
    let block = boxed(format!(" {} · {} · {} ", o.scope.period.name(), o.measure.name(), what));
    let inner = block.inner(area);
    f.render_widget(block, area);
    if slices.is_empty() {
        f.render_widget(Paragraph::new(Span::styled("nothing yet (d period, v measure)", dim())), inner);
        return;
    }
    // half blocks: two square pixels per cell, each its own color; a
    // circle when the pie is twice as wide as high
    let h = inner.height.min(inner.width / 4).clamp(4, 10);
    let top = inner.y + 1.min(inner.height.saturating_sub(h));
    let pie = Rect { x: inner.x + 2, y: top, width: h * 2, height: h };
    let legend = Rect { x: inner.x + h * 2 + 6, y: top, width: inner.width.saturating_sub(h * 2 + 6), height: inner.height.saturating_sub(top - inner.y) };
    let colors = palette();
    // each slice from its start angle, clockwise from 12 o'clock
    let mut bounds = vec![];
    let mut acc = 0.0;
    for (_, v) in &slices {
        bounds.push(acc);
        acc += v / total;
    }
    let (w, ht) = (pie.width as usize, pie.height as usize * 2);
    let mut points: Vec<Vec<(f64, f64)>> = vec![vec![]; slices.len()];
    for px in 0..w {
        for py in 0..ht {
            let x = (px as f64 + 0.5) / w as f64 * 2.0 - 1.0;
            let y = (py as f64 + 0.5) / ht as f64 * 2.0 - 1.0;
            if x * x + y * y > 1.0 {
                continue;
            }
            let turn = (x.atan2(y) / std::f64::consts::TAU).rem_euclid(1.0);
            let n = bounds.iter().rposition(|b| *b <= turn).unwrap_or(0);
            points[n].push((x, y));
        }
    }
    let canvas = Canvas::default().marker(ratatui::symbols::Marker::HalfBlock).x_bounds([-1.0, 1.0]).y_bounds([-1.0, 1.0]).paint(|ctx| {
        for (n, p) in points.iter().enumerate() {
            ctx.draw(&Points { coords: p, color: colors[n % colors.len()] });
        }
    });
    f.render_widget(canvas, pie);
    // names as wide as the legend allows
    let nw = (legend.width as usize).saturating_sub(4 + 7 + 5).clamp(6, 16);
    let mut lines: Vec<Line> = slices
        .iter()
        .enumerate()
        .map(|(n, (name, v))| {
            let here = n == o.sel;
            let style = if here { Style::default().add_modifier(Modifier::BOLD) } else { Style::default() };
            Line::from(vec![
                Span::raw(if here { "› " } else { "  " }),
                Span::styled("■ ", Style::default().fg(colors[n % colors.len()])),
                Span::styled(format!("{:<nw$} {:>6} {:>3.0}%", cut(name, nw), o.measure.show(*v), v / total * 100.0, nw = nw), style),
            ])
        })
        .collect();
    let n = o.shown().map_or_else(|| stats::sum(&o.stats), |s| s.numbers.clone());
    lines.push(Line::default());
    lines.push(Line::from(Span::styled(format!("you {} · agents {}", hm(n.you), hm(n.agents)), dim())));
    for s in &stats::conf().sums {
        lines.push(Line::from(Span::styled(format!("{} {}", stats::human(n.sum(&s.name)), s.name), dim())));
    }
    f.render_widget(Paragraph::new(lines), legend);
}

/// the pie overlay (and the one beside the lists)
pub(super) struct Pie {
    pub(super) scope: Scope,
    pub(super) measure: Measure,
    /// the store whose items are shown, None: stores
    pub(super) zoom: Option<usize>,
    /// the items opened in it, the last one is shown
    pub(super) open: Vec<String>,
    /// the numbers of the last opened item
    inner: Option<stats::StoreStats>,
    /// the selected slice
    pub(super) sel: usize,
    /// per store, for the period
    pub(super) stats: Vec<stats::StoreStats>,
}

impl Pie {
    /// on a store's tab its items, on the all tab the stores
    pub(super) fn new(scope: Scope, sel: usize) -> Pie {
        Pie { scope, measure: Measure::Time, zoom: scope.only, open: vec![], inner: None, sel, stats: vec![] }
    }

    pub(super) fn refresh(&mut self, srcs: &[Loaded]) {
        let now = util::timestamp();
        let logs: Vec<Vec<LogLine>> = srcs.iter().map(|s| crate::log::read(&s.root, self.scope.stats_from(now), now)).collect();
        self.refresh_with(srcs, &logs, now);
    }

    pub(super) fn refresh_with(&mut self, srcs: &[Loaded], logs: &[Vec<LogLine>], now: i64) {
        self.stats = self.scope.stats(srcs, logs, now);
        self.inner = self.zoom.zip(self.open.last()).map(|(n, id)| {
            let log = &within(logs, self.scope.stats_from(now), now)[n];
            stats::of_store(&srcs[n].store, log, &srcs[n].user, self.scope.period, now, Some(id))
        });
    }

    /// the numbers of the opened item or store, None: all stores
    fn shown(&self) -> Option<&stats::StoreStats> {
        self.inner.as_ref().or_else(|| self.zoom.map(|n| &self.stats[n]))
    }

    /// one level up; false at the top
    pub(super) fn back(&mut self, srcs: &[Loaded]) -> bool {
        if self.open.pop().is_some() {
            self.refresh(srcs);
        } else if self.scope.only.is_none() && self.zoom.is_some() {
            self.zoom = None;
        } else {
            return false;
        }
        true
    }

    /// (name, value) of the slices, largest first
    pub(super) fn slices(&self, srcs: &[Loaded]) -> Vec<(String, f64)> {
        let mut v: Vec<(String, f64)> = match self.shown() {
            None => srcs.iter().zip(&self.stats).map(|(s, st)| (s.name.clone(), self.measure.of(&st.numbers))).collect(),
            Some(s) => s.groups.iter().map(|g| (if g.id.is_empty() { "other".into() } else { g.id.clone() }, self.measure.of(&g.numbers))).collect(),
        };
        v.retain(|(_, x)| *x > 0.0);
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v
    }

    /// v the next measure, j a slice down, <cr> into a store or an item with others in it
    pub(super) fn key(&mut self, code: KeyCode, srcs: &[Loaded]) {
        match code {
            KeyCode::Char('v') => self.measure = self.measure.next(),
            KeyCode::Char('j') | KeyCode::Down => self.sel = (self.sel + 1).min(self.slices(srcs).len().saturating_sub(1)),
            KeyCode::Enter if self.zoom.is_none() => {
                let name = self.slices(srcs).get(self.sel).map(|(n, _)| n.clone());
                self.zoom = name.and_then(|n| srcs.iter().position(|s| s.name == n));
                self.sel = 0;
            }
            KeyCode::Enter => {
                let name = self.slices(srcs).get(self.sel).map(|(n, _)| n.clone());
                let store = self.zoom.map(|n| &srcs[n].store);
                // an item's own time is shown under its own id: no way deeper
                let deeper = |id: &String| self.open.last() != Some(id) && store.and_then(|s| s.get_item(id)).is_some_and(|i| !i.children().is_empty());
                if let Some(id) = name.filter(deeper) {
                    self.open.push(id);
                    self.sel = 0;
                    self.refresh(srcs);
                }
            }
            _ => (),
        }
    }
}
