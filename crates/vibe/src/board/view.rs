//! The status screen as a picture: a board and keys in, a frame out. Nothing here reads a file, a
//! clock, the environment or a terminal.
use std::path::{Path, PathBuf};

use ratatui_core::buffer::CellWidth;
use ratatui_core::layout::Rect;
use ratatui_core::style::{Modifier, Style as Look};
use ratatui_core::terminal::Frame;
use ratatui_core::text::{Line, Span};
use vibe_spec::{PlanTask, TaskStatus};

use super::facts::{Plan, RepoGit};
use super::plain::progress;
use super::rows::{Board, Progress, Row, Status, age, status_text};
use crate::ui::style::{Depth, LINE, PAPER, SMOKE, Style, Tone, VOLT, WARN};

/// The smallest screen that shows tasks.
const SMALLEST: (u16, u16) = (24, 5);
/// From this many columns the screen has the logo and all columns.
const FULL: u16 = 72;
/// Lines wider than this are hard to follow with the eye.
const WIDEST: usize = 120;
const BAR: usize = 8;
/// Room for a label such as `Folder` before its value.
const LABEL: usize = 8;

/// What a key press means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Open,
    Back,
    PageUp,
    PageDown,
    Home,
    End,
    ToggleIdle,
    Refresh,
    Help,
    Quit,
}

/// What the caller has to do after a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    Quit,
    /// Read everything again now.
    Refresh,
    /// Make boards with or without idle folders from now on.
    ShowIdle(bool),
}

/// The screen: the last board, what is selected and which page is open.
pub struct View {
    style: Style,
    home: PathBuf,
    /// `None` until the first board arrives.
    board: Option<Board>,
    selected: usize,
    details: bool,
    help: bool,
    show_idle: bool,
    /// Whether a key was pressed. Until then the marker stays on the first row.
    touched: bool,
    /// How long no news has come, when that is worth a line.
    stale: Option<u64>,
    /// The first visible line of the list.
    top: usize,
    /// The first visible line of the details or the help.
    scroll: usize,
    /// How far a page key moves; the last frame decides it.
    page: usize,
}

impl View {
    /// An empty screen. Paths below `home` start with `~`.
    pub fn new(style: Style, home: PathBuf) -> View {
        View {
            style,
            home,
            board: None,
            selected: 0,
            details: false,
            help: false,
            show_idle: false,
            touched: false,
            stale: None,
            top: 0,
            scroll: 0,
            page: 1,
        }
    }

    /// Takes a new board. Until the first key the first row is selected. After that the selected
    /// folder stays selected; when it is gone, the row in its place is.
    pub fn update(&mut self, board: Board) {
        let folder = |row: &Row| row.facts.place.path.clone();
        let old = self.row().filter(|_| self.touched).map(folder);
        let same = old.and_then(|old| board.rows.iter().position(|row| folder(row) == old));
        if let Some(index) = same {
            self.selected = index;
        } else {
            let last = board.rows.len().saturating_sub(1);
            self.selected = if self.touched {
                self.selected.min(last)
            } else {
                0
            };
            if self.details {
                self.details = false;
                self.scroll = 0;
            }
        }
        self.board = Some(board);
    }

    /// How long no news has come from the files, when that is worth a line.
    pub fn not_updated(&mut self, seconds: Option<u64>) {
        self.stale = seconds;
    }

    /// Applies one key.
    pub fn key(&mut self, key: Key) -> Effect {
        self.touched = true;
        match key {
            Key::Quit => return Effect::Quit,
            Key::Refresh => return Effect::Refresh,
            Key::Help => {
                self.help = !self.help;
                self.scroll = 0;
            }
            Key::Back if self.help || self.details => {
                self.details &= self.help;
                self.help = false;
                self.scroll = 0;
            }
            _ if self.help => self.scroll_by(key, true),
            Key::PageUp | Key::PageDown | Key::Home | Key::End if self.details => {
                self.scroll_by(key, false);
            }
            Key::Open if self.row().is_some() => {
                self.details = true;
                self.scroll = 0;
            }
            Key::ToggleIdle if !self.details => {
                self.show_idle = !self.show_idle;
                return Effect::ShowIdle(self.show_idle);
            }
            Key::Open | Key::Back | Key::ToggleIdle => {}
            _ => self.select(key),
        }
        Effect::None
    }

    fn row(&self) -> Option<&Row> {
        self.board.as_ref()?.rows.get(self.selected)
    }

    fn select(&mut self, key: Key) {
        let last = (self.board.as_ref()).map_or(0, |board| board.rows.len().saturating_sub(1));
        let to = match key {
            Key::Up => self.selected.saturating_sub(1),
            Key::Down => self.selected + 1,
            Key::PageUp => self.selected.saturating_sub(self.page),
            Key::PageDown => self.selected + self.page,
            Key::Home => 0,
            Key::End => last,
            _ => return,
        }
        .min(last);
        if to != self.selected {
            self.selected = to;
            self.scroll = 0;
        }
    }

    fn scroll_by(&mut self, key: Key, lines: bool) {
        self.scroll = match key {
            Key::Up if lines => self.scroll.saturating_sub(1),
            Key::Down if lines => self.scroll.saturating_add(1),
            Key::PageUp => self.scroll.saturating_sub(self.page),
            Key::PageDown => self.scroll.saturating_add(self.page),
            Key::Home => 0,
            // The next frame knows where the end is.
            Key::End => usize::MAX,
            _ => self.scroll,
        };
    }

    /// Draws the whole screen. `now` is in epoch seconds.
    pub fn draw(&mut self, frame: &mut Frame, now: u64) {
        let area = frame.area();
        if area.width < SMALLEST.0 || area.height < SMALLEST.1 {
            frame.render_widget(Line::raw("Resize | q Quit"), area);
            return;
        }
        let margin = match area.width {
            96.. => 3,
            76.. => 2,
            40.. => 1,
            _ => 0,
        };
        let pen = Pen {
            style: self.style,
            home: &self.home,
            width: usize::from(area.width - 2 * margin).min(WIDEST),
            full: area.width >= FULL,
            now,
        };
        let height = usize::from(area.height);
        let rule = height >= 12;
        let mut lines = pen.header(self.board.as_ref(), height);
        // The lines below the page: the rule, the notice of old news and the keys.
        let below = 1 + usize::from(rule) + usize::from(self.stale.is_some());
        let room = height.saturating_sub(lines.len() + below);

        let mut position = String::new();
        match (
            &self.board,
            self.board.as_ref().and_then(|b| b.rows.get(self.selected)),
        ) {
            (board, row) if self.help || (self.details && row.is_some()) => {
                let page = match row {
                    Some(row) if !self.help => {
                        lines.push(pen.title(row));
                        pen.details(row)
                    }
                    _ => pen.help(board.as_ref()),
                };
                let room = height.saturating_sub(lines.len() + below);
                self.page = room.saturating_sub(1).max(1);
                self.scroll = self.scroll.min(page.len().saturating_sub(room));
                if page.len() > room {
                    let end = self.scroll + room;
                    position = format!("{}-{end} / {}", self.scroll + 1, page.len());
                }
                lines.extend(page.into_iter().skip(self.scroll).take(room));
            }
            (None, _) => lines.push(pen.quiet("Reading the folders")),
            (Some(board), row) => {
                let notice = pen.notice(&board.problems).filter(|_| room >= 6);
                let room = room - usize::from(notice.is_some());
                let body = match row {
                    Some(row) => {
                        let list = pen.list(board, self.selected, self.top, room);
                        (self.top, self.page) = (list.top, list.page);
                        let mut body = list.lines;
                        let rest = room - body.len();
                        if rest >= 3 {
                            body.push(Line::default());
                            body.extend(pen.summary(row, rest - 1));
                        }
                        body
                    }
                    None => pen.nothing(board.idle),
                };
                lines.extend(body.into_iter().take(room));
                if let Some(notice) = notice {
                    lines.resize(height - below - 1, Line::default());
                    lines.push(notice);
                }
            }
        }
        lines.resize(height - below, Line::default());
        if let Some(seconds) = self.stale {
            lines.push(pen.not_updated(seconds));
        }
        if rule {
            lines.push(pen.rule().into());
        }
        let idle = self.board.as_ref().map_or(0, |board| board.idle);
        let keys = if self.help {
            pen.help_keys()
        } else if self.details {
            pen.details_keys()
        } else {
            pen.list_keys(self.show_idle, idle)
        };
        lines.push(pen.key_line(keys, &position));

        // `Line` as a widget places a span by a width that misses halfwidth katakana sound
        // marks; `set_line` continues where the text ended.
        let width = pen.width as u16;
        let buffer = frame.buffer_mut();
        for (line, y) in lines.into_iter().zip(area.y..area.bottom()) {
            buffer.set_style(Rect::new(area.x + margin, y, width, 1), line.style);
            buffer.set_line(area.x + margin, y, &line, width);
        }
    }
}

/// The visible part of the list, and where it is.
struct List {
    lines: Vec<Line<'static>>,
    top: usize,
    page: usize,
}

/// One line of the list.
enum Entry<'a> {
    Group(&'a str),
    Task(usize, &'a Row),
}

/// The widths of the list. A column that does not fit has no width.
struct Columns {
    mark: usize,
    task: usize,
    flow: usize,
    plan: usize,
    bar: bool,
    status: usize,
    gap: usize,
}

/// Makes lines of one width in one style.
pub(super) struct Pen<'a> {
    pub(super) style: Style,
    home: &'a Path,
    pub(super) width: usize,
    full: bool,
    now: u64,
}

impl Pen<'_> {
    pub(super) fn pick(&self, unicode: &'static str, ascii: &'static str) -> &'static str {
        if self.style.unicode { unicode } else { ascii }
    }

    /// The mark of a value that Git has not given yet.
    pub(super) fn pending(&self) -> &'static str {
        self.pick("\u{2026}", "...")
    }

    fn dash(&self) -> &'static str {
        self.pick("\u{2014}", "-")
    }

    fn dot(&self) -> &'static str {
        self.style.glyphs().mute
    }

    fn not_updated(&self, seconds: u64) -> Line<'static> {
        let text = format!("! Not updated for {}.", age(0, seconds));
        self.paint(WARN, self.cut(&text, self.width)).into()
    }

    fn tint(&self, tone: Tone) -> Look {
        Look::new().fg(self.style.color(tone))
    }

    pub(super) fn paint(&self, tone: Tone, text: impl Into<String>) -> Span<'static> {
        Span::styled(text.into(), self.tint(tone))
    }

    fn quiet(&self, text: &str) -> Line<'static> {
        self.paint(SMOKE, self.cut(text, self.width)).into()
    }

    /// The indent of everything below a rail.
    pub(super) fn mark(&self) -> usize {
        if self.width >= 60 { 3 } else { 2 }
    }

    /// `text` in at most `width` cells; the start stays.
    pub(super) fn cut(&self, text: &str, width: usize) -> String {
        if cells(text) <= width {
            return text.to_string();
        }
        if width == 0 {
            return String::new();
        }
        let mut left = width - 1;
        let mut out = String::new();
        for part in graphemes(text) {
            let Some(rest) = left.checked_sub(cells(&part)) else {
                break;
            };
            left = rest;
            out.push_str(&part);
        }
        out + self.pick("\u{2026}", "~")
    }

    /// `text` in at most `width` cells; the end stays.
    fn cut_start(&self, text: &str, width: usize) -> String {
        self.cut_start_with(self.pick("\u{2026}", "~"), text, width)
    }

    fn cut_start_with(&self, mark: &str, text: &str, width: usize) -> String {
        if cells(text) <= width {
            return text.to_string();
        }
        if width == 0 {
            return String::new();
        }
        if width < cells(mark) {
            return mark[..width].to_string();
        }
        let parts = graphemes(text);
        let mut left = width - cells(mark);
        let mut from = parts.len();
        for (index, part) in parts.iter().enumerate().rev() {
            let Some(rest) = left.checked_sub(cells(part)) else {
                break;
            };
            left = rest;
            from = index;
        }
        mark.to_string() + &parts[from..].concat()
    }

    /// `path` in at most `width` cells, from the start of a folder name if one is left.
    /// In ASCII the mark is not `~`, which would read as the home folder.
    fn cut_path(&self, path: &str, width: usize) -> String {
        let mark = self.pending();
        let text = self.cut_start_with(mark, path, width);
        match text.find('/') {
            Some(at) if text != path => mark.to_string() + &text[at..],
            _ => text,
        }
    }

    /// `text` in exactly `width` cells.
    fn fit(&self, text: &str, width: usize) -> String {
        let text = self.cut(text, width);
        let fill = width.saturating_sub(cells(&text));
        text + &" ".repeat(fill)
    }

    /// Breaks `text` at spaces, or inside a word that is longer than a line.
    fn wrap(&self, text: &str, width: usize) -> Vec<String> {
        let width = width.max(2);
        let mut lines = vec![String::new()];
        let mut used = 0;
        for word in text.split_whitespace() {
            let long = cells(word);
            if used > 0 && used + 1 + long > width {
                lines.push(String::new());
                used = 0;
            }
            if used > 0 {
                push(&mut lines, " ");
                used += 1;
            }
            for part in graphemes(word) {
                let size = cells(&part);
                if used + size > width {
                    lines.push(String::new());
                    used = 0;
                }
                push(&mut lines, &part);
                used += size;
            }
        }
        lines
    }

    fn rule(&self) -> Span<'static> {
        self.paint(LINE, self.pick("\u{2500}", "-").repeat(self.width))
    }

    /// `title ───── note`
    pub(super) fn rail(&self, title: &str, note: &str) -> Line<'static> {
        let bold = Look::new().add_modifier(Modifier::BOLD);
        let note = if cells(note) + 12 > self.width {
            ""
        } else {
            note
        };
        let after = if note.is_empty() { 0 } else { cells(note) + 1 };
        let title = self.cut(title, self.width - after - 4);
        let rule = self.width - cells(&title) - 1 - after;
        let mut spans = vec![
            Span::styled(title, bold),
            self.paint(
                LINE,
                format!(" {}", self.pick("\u{2500}", "-").repeat(rule)),
            ),
        ];
        if !note.is_empty() {
            spans.push(self.paint(SMOKE, format!(" {note}")));
        }
        spans.into()
    }

    /// The spans on the left and `right` at the right edge, if both fit.
    pub(super) fn spread(
        &self,
        mut left: Vec<Span<'static>>,
        right: Span<'static>,
    ) -> Line<'static> {
        let used: usize = left.iter().map(|span| cells(&span.content)).sum();
        let size = cells(&right.content);
        if size > 0 && used + 1 + size <= self.width {
            left.push(Span::raw(" ".repeat(self.width - used - size)));
            left.push(right);
        }
        left.into()
    }

    fn header(&self, board: Option<&Board>, height: usize) -> Vec<Line<'static>> {
        let rows = || board.iter().flat_map(|board| &board.rows);
        let tasks = rows().filter(|row| row.status != Status::Idle).count();
        let waiting = rows().filter(|row| row.status.needs_you()).count();
        let tasks = match (board, tasks) {
            (None, _) => String::new(),
            (_, 1) => "1 task".to_string(),
            _ => format!("{tasks} tasks"),
        };
        let tasks = self.paint(SMOKE, tasks);
        let may_wait = rows().any(|row| {
            let planned = match &row.facts.plan {
                Plan::Read(plan) => !plan.tasks.is_empty(),
                plan => *plan == Plan::InStore,
            };
            row.state == "feature.plan" && planned && !row.changed_known
        });
        let waiting = match (board, waiting) {
            (None, _) => Span::default(),
            // What could not be read can hide a task that waits.
            (Some(board), 0) if may_wait || !board.problems.is_empty() => Span::default(),
            (_, 0) => self.paint(SMOKE, "nothing needs you"),
            (_, 1) => self.paint(WARN, "1 needs you"),
            _ => self.paint(WARN, format!("{waiting} need you")),
        };
        let name = Span::styled("vibe", Look::new().add_modifier(Modifier::BOLD));
        let mut lines = Vec::new();
        if self.full && height >= 16 {
            if height >= 22 {
                lines.push(Line::default());
            }
            let block = self.pick("\u{2588}\u{2588}", "##");
            let logo = |text: String| self.paint(VOLT, text);
            let first = vec![logo(format!("{block}      {block}   ")), name];
            lines.push(self.spread(first, tasks));
            lines.push(vec![logo(format!(" {block}    {block}    ")), waiting].into());
        } else {
            lines.push(self.spread(vec![name, Span::raw("  "), waiting], tasks));
        }
        if height >= 14 {
            lines.push(Line::default());
        }
        lines
    }

    /// The first problem that belongs to no row, and how many more there are. A text that does
    /// not fit loses the start of its path, not its message.
    fn notice(&self, problems: &[String]) -> Option<Line<'static>> {
        let first = self.style.clean(problems.first()?);
        let room = self.width - self.mark();
        let more = match problems.len() - 1 {
            0 if cells(&first) <= room => String::new(),
            0 => "  ? for all".to_string(),
            more => format!("  +{more}, ? for all"),
        };
        let mark = format!("{:<1$}", self.style.glyphs().warn, self.mark());
        let room = room.saturating_sub(cells(&more));
        let text = match first.split_once(": ") {
            Some((path, message)) if cells(&first) > room && path.contains('/') => {
                let message = format!(": {message}");
                match room.checked_sub(cells(&message)) {
                    Some(left) if left > cells(self.pending()) => {
                        self.cut_path(path, left) + &message
                    }
                    _ => self.cut(&message[2..], room),
                }
            }
            _ => self.cut(&first, room),
        };
        Some(
            vec![
                self.paint(WARN, mark),
                Span::raw(text),
                self.paint(SMOKE, more),
            ]
            .into(),
        )
    }

    /// The list as large as it needs to be, at most `room` lines.
    fn list(&self, board: &Board, selected: usize, top: usize, room: usize) -> List {
        let mut entries = Vec::new();
        let mut at = 0;
        for (index, row) in board.rows.iter().enumerate() {
            if index == 0 || board.rows[index - 1].group != row.group {
                entries.push(Entry::Group(&row.group));
            }
            if index == selected {
                at = entries.len();
            }
            entries.push(Entry::Task(index, row));
        }
        let columns = self.columns(&board.rows);
        let position = format!("{} / {}", selected + 1, board.rows.len());
        let mut lines = vec![self.rail("Tasks", &position)];
        if room >= 6 {
            lines.push(self.heads(&columns));
        }
        let height = entries.len().min(room - lines.len());
        let mut top = top.min(entries.len() - height);
        if at < top + 1 {
            top = at.saturating_sub(1);
        }
        if at >= top + height {
            top = at + 1 - height;
        }
        let shown = &entries[top..top + height];
        for (index, entry) in shown.iter().enumerate() {
            lines.push(match entry {
                Entry::Group(name) => self.group(name),
                // The project of the first visible tasks stays readable.
                Entry::Task(_, row)
                    if index == 0 && height >= 3 && matches!(shown[1], Entry::Task(..)) =>
                {
                    self.group(&row.group)
                }
                Entry::Task(index, row) => self.task(row, &columns, *index == selected),
            });
        }
        let tasks = (shown.iter())
            .filter(|entry| matches!(entry, Entry::Task(..)))
            .count();
        List {
            lines,
            top,
            page: tasks.saturating_sub(1).max(1),
        }
    }

    fn group(&self, name: &str) -> Line<'static> {
        self.quiet(&format!(" {}", self.style.clean(name)))
    }

    /// Fits the columns to their texts. The bar goes first, then the flow, then the plan.
    fn columns(&self, rows: &[Row]) -> Columns {
        let widest = |head: &str, width: &dyn Fn(&Row) -> usize| {
            (rows.iter().map(width)).max().unwrap_or(0).max(cells(head))
        };
        let mark = self.mark();
        let name = widest("Task", &|row| {
            cells(&self.style.clean(&row.name)) + cells(&extra_repos(row))
        });
        let flow = widest("Flow", &|row| cells(&self.style.clean(&row.state)));
        let plan = |bar: bool| {
            widest("Plan", &|row| {
                cells(&progress(row.progress, &self.style))
                    + match row.progress {
                        Progress::Count { .. } if bar => BAR + 2,
                        _ => 0,
                    }
            })
        };
        let status = widest("Status", &|row| self.status_width(row));
        let gap = if self.width >= 40 { 2 } else { 1 };
        for (bar, flow, plan) in [
            (true, flow, plan(true)),
            (false, flow, plan(false)),
            (false, 0, plan(false)),
            (false, 0, 0),
        ] {
            let gaps = 1 + usize::from(flow > 0) + usize::from(plan > 0);
            let room = self
                .width
                .saturating_sub(mark + flow + plan + status + gaps * gap);
            if room >= name.min(if self.full { 6 } else { 12 }) {
                let spare = room.saturating_sub(name) / gaps;
                return Columns {
                    mark,
                    task: room.min(name),
                    flow,
                    plan,
                    bar,
                    status,
                    gap: gap + spare.min(6),
                };
            }
        }
        let task = name.min(7);
        Columns {
            mark,
            task,
            flow: 0,
            plan: 0,
            bar: false,
            status: self.width - mark - task - gap,
            gap,
        }
    }

    fn heads(&self, columns: &Columns) -> Line<'static> {
        let mut text = " ".repeat(columns.mark);
        for (head, width) in [
            ("Task", columns.task),
            ("Flow", columns.flow),
            ("Plan", columns.plan),
        ] {
            if width > 0 {
                text.push_str(&self.fit(head, width + columns.gap));
            }
        }
        self.quiet(&(text + "Status"))
    }

    fn task(&self, row: &Row, columns: &Columns, selected: bool) -> Line<'static> {
        let here = if selected {
            self.style.glyphs().here
        } else {
            ""
        };
        let gap = " ".repeat(columns.gap);
        let extra = extra_repos(row);
        let room = columns.task.saturating_sub(cells(&extra));
        let name = self.cut(&self.style.clean(&row.name), room) + &extra;
        let mut spans = vec![
            self.paint(VOLT, self.fit(here, columns.mark)),
            Span::raw(self.fit(&name, columns.task) + &gap),
        ];
        if columns.flow > 0 {
            let flow = self.fit(&self.style.clean(&row.state), columns.flow);
            spans.push(Span::raw(flow + &gap));
        }
        if columns.plan > 0 {
            let words = progress(row.progress, &self.style);
            let mut room = columns.plan;
            if let (true, Progress::Count { done, total }) = (columns.bar, row.progress) {
                let filled = (done * BAR).checked_div(total).unwrap_or(0).min(BAR);
                let part = |glyph: &str, count| glyph.repeat(count);
                spans.push(self.paint(VOLT, part(self.pick("\u{2588}", "#"), filled)));
                spans.push(self.paint(SMOKE, part(self.pick("\u{2591}", "-"), BAR - filled)));
                spans.push(Span::raw("  "));
                room -= BAR + 2;
            }
            spans.push(Span::raw(self.fit(&words, room) + &gap));
        }
        spans.push(self.status(row, columns.status));
        let line = Line::from(spans);
        if !selected {
            return line;
        }
        let bold = Look::new().add_modifier(Modifier::BOLD);
        line.style(match self.style.depth {
            Depth::Off => bold.add_modifier(Modifier::REVERSED),
            // Sixteen colours have one grey, so a grey text would vanish on a grey row.
            Depth::Ansi16 => bold,
            _ => (bold.fg(self.style.color(PAPER))).bg(self.style.color(LINE)),
        })
    }

    fn symbol(&self, row: &Row) -> String {
        let symbol = row.status.symbol(&self.style.glyphs());
        format!("{symbol:<0$}", self.mark())
    }

    /// The status, without its age when that does not fit.
    fn status(&self, row: &Row, width: usize) -> Span<'static> {
        let symbol = self.symbol(row);
        let mut words = status_text(row, self.now).replace('\u{b7}', self.dot());
        if cells(&symbol) + cells(&words) > width {
            words = row.status.word().to_string();
        }
        self.paint(row.status.tone(), self.cut(&(symbol + &words), width))
    }

    /// The width of the status with a three-cell age, so that the columns do not move with time.
    fn status_width(&self, row: &Row) -> usize {
        let words = status_text(row, self.now);
        let age = (words.strip_prefix(row.status.word()))
            .and_then(|rest| rest.rsplit_once(' '))
            .map_or(3, |(_, age)| cells(age));
        self.mark() + cells(&words) + 3_usize.saturating_sub(age)
    }

    /// The selected task below the list, in at most `room` lines. The least useful lines go first.
    fn summary(&self, row: &Row, room: usize) -> Vec<Line<'static>> {
        let mut entries = vec![
            (3, "Flow", self.steps(&row.facts.state)),
            (4, "Spec", self.spec(row)),
            (1, "Next", self.next(row).into()),
            (2, "Folder", self.folder(row)),
        ];
        let problems = own_problems(row);
        if let Some(first) = problems.first() {
            let more = match problems.len() - 1 {
                0 => String::new(),
                more => format!("  +{more}"),
            };
            let room = self.value_width().saturating_sub(cells(&more));
            let text = self.cut(&self.style.clean(first), room) + &more;
            entries.push((0, "Problem", self.paint(WARN, text).into()));
        }
        let rank = |entry: &(usize, &str, Line)| entry.0;
        while entries.len() > room - 1 {
            let worst = entries.iter().map(rank).max();
            entries.retain(|entry| Some(rank(entry)) != worst);
        }
        let mut lines = vec![self.title(row)];
        lines.extend(
            entries
                .into_iter()
                .map(|(_, label, value)| self.entry(label, value)),
        );
        lines
    }

    /// The name of the task and its last change, if that is known.
    fn title(&self, row: &Row) -> Line<'static> {
        let changed =
            row.changed
                .filter(|_| row.changed_known)
                .map(|changed| match age(changed, self.now) {
                    age if age == "now" => "changed now".to_string(),
                    age => format!("changed {age} ago"),
                });
        let name = self.style.clean(&row.name);
        self.rail(&name, &changed.unwrap_or_default())
    }

    fn value_width(&self) -> usize {
        self.width - self.mark() - LABEL
    }

    fn entry(&self, label: &str, value: Line<'static>) -> Line<'static> {
        let label = format!("{:1$}{label:<2$}", "", self.mark(), LABEL);
        let mut spans = vec![self.paint(SMOKE, label)];
        spans.extend(value.spans);
        spans.into()
    }

    /// Where the flow is: every step, or only the current one when there is no room.
    fn steps(&self, state: &str) -> Line<'static> {
        let (flow, phase) = state.split_once('.').unwrap_or((state, ""));
        let steps: &[(&str, &str)] = match flow {
            "feature" => &[
                ("design", "design"),
                ("plan", "plan"),
                ("impl", "build"),
                ("verify", "verify"),
                ("compound", "wrap up"),
            ],
            "quick" => &[("triage", "triage"), ("fix", "fix"), ("verify", "verify")],
            "strategy" => &[("brainstorm", "brainstorm"), ("spec", "spec")],
            "setup" => &[("detect", "detect"), ("apply", "apply")],
            _ => &[],
        };
        let Some(current) = steps.iter().position(|(key, _)| *key == phase) else {
            let state = self.style.clean(state);
            return self.cut(&state, self.value_width()).into();
        };
        let glyphs = self.style.glyphs();
        let mut spans = Vec::new();
        for (index, (_, word)) in steps.iter().enumerate() {
            let space = if index == 0 { "" } else { "  " };
            spans.extend(match index {
                _ if index < current => vec![
                    self.paint(SMOKE, format!("{space}{word} ")),
                    self.paint(VOLT, glyphs.ok),
                ],
                _ if index == current => vec![
                    Span::styled(
                        format!("{space}{word} "),
                        Look::new().add_modifier(Modifier::BOLD),
                    ),
                    self.paint(VOLT, glyphs.here),
                ],
                _ => vec![self.paint(SMOKE, format!("{space}{word}"))],
            });
        }
        let line = Line::from(spans);
        if line.width() <= self.value_width() {
            return line;
        }
        let word = steps[current].1;
        let short = format!("{word}, step {} of {}", current + 1, steps.len());
        self.cut(&short, self.value_width()).into()
    }

    fn file(&self, path: &Path) -> Line<'static> {
        let name = path.file_name().unwrap_or(path.as_os_str());
        let name = self.style.clean(&name.to_string_lossy());
        self.cut_start(&name, self.value_width()).into()
    }

    fn spec(&self, row: &Row) -> Line<'static> {
        match &row.facts.design {
            Some(design) => self.file(design),
            None => self.paint(SMOKE, self.dash()).into(),
        }
    }

    /// The first task that is not done.
    fn next(&self, row: &Row) -> String {
        let text = match &row.facts.plan {
            Plan::Read(plan) if !plan.tasks.is_empty() => {
                match plan
                    .tasks
                    .iter()
                    .find(|task| task.status != TaskStatus::Done)
                {
                    Some(task) => match &task.title {
                        Some(title) => format!("{}  {title}", task.id),
                        None => task.id.clone(),
                    },
                    None if plan.tasks.len() == 1 => "the only task is done".to_string(),
                    None => format!("all {} tasks done", plan.tasks.len()),
                }
            }
            _ => return progress(row.progress, &self.style),
        };
        self.cut(&self.style.clean(&text), self.value_width())
    }

    fn short_path(&self, path: &Path) -> String {
        let below = (!self.home.as_os_str().is_empty())
            .then(|| path.strip_prefix(self.home).ok())
            .flatten();
        let text = match below {
            Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
            Some(rest) => format!("~/{}", rest.display()),
            None => path.display().to_string(),
        };
        self.style.clean(&text)
    }

    /// The path, then the branch and the unsaved files as far as they fit.
    fn folder(&self, row: &Row) -> Line<'static> {
        let path = self.short_path(&row.facts.place.path);
        // Without any repository an old answer is no answer, not a folder outside Git.
        let git = (row.facts.git.as_ref()).filter(|git| !(git.old && git.repos.is_empty()));
        let repos = git.map_or(&[][..], |git| &git.repos);
        let old = repos.iter().map(old).find(|note| !note.is_empty());
        let branch = match (git, repos) {
            (None, _) => format!("branch {}", self.pending()),
            (_, []) => String::new(),
            (_, [repo]) => self.branch(repo),
            (_, repos) => format!("{} repositories", repos.len()),
        };
        let unsaved = match git {
            Some(_) if repos.is_empty() => String::new(),
            _ => {
                let all = repos.iter().map(|repo| repo.unsaved).sum::<Option<usize>>();
                self.unsaved(all.filter(|_| git.is_some()))
            }
        };
        self.with_notes(&path, &branch, &[&unsaved, old.unwrap_or_default()])
    }

    fn branch(&self, repo: &RepoGit) -> String {
        match (&repo.branch, repo.unsaved) {
            (Some(branch), _) => format!("branch {}", self.style.clean(branch)),
            (None, None) => format!("branch {}", self.pending()),
            (None, Some(_)) => "no branch".to_string(),
        }
    }

    fn unsaved(&self, files: Option<usize>) -> String {
        match files {
            None => format!("{} unsaved files", self.pending()),
            Some(0) => "no unsaved files".to_string(),
            Some(1) => "1 unsaved file".to_string(),
            Some(files) => format!("{files} unsaved files"),
        }
    }

    /// The notes of a Git line, in `room` cells if the branch can make them fit: it keeps its
    /// end, down to 8 cells, and then it is left out. The other notes are never cut.
    fn notes(&self, branch: &str, kept: &[&str], room: usize) -> String {
        let tail: String = kept.iter().map(|note| format!("    {note}")).collect();
        let left = room.saturating_sub(cells(&tail) + 4);
        let branch = match branch.strip_prefix("branch ") {
            _ if branch.is_empty() => None,
            _ if cells(branch) <= left => Some(branch.to_string()),
            Some(name) => left
                .checked_sub(7)
                .filter(|space| *space >= 8)
                .map(|space| format!("branch {}", self.cut_start(name, space))),
            None => None,
        };
        match branch {
            Some(branch) => format!("    {branch}{tail}"),
            None => tail,
        }
    }

    /// `path` with the branch and the notes that always stay. The branch gives way first, then
    /// the path, then the space between the notes.
    fn with_notes(&self, path: &str, branch: &str, kept: &[&str]) -> Line<'static> {
        let kept: Vec<&str> = (kept.iter().copied())
            .filter(|note| !note.is_empty())
            .collect();
        let width = self.value_width();
        let line = |room: usize, tail: String| -> Line<'static> {
            let path = Span::raw(self.cut_path(path, room));
            vec![path, self.paint(SMOKE, tail)].into()
        };
        let whole = width.saturating_sub(cells(path));
        let tail = self.notes(branch, &kept, whole);
        if cells(&tail) <= whole {
            return line(width - cells(&tail), tail);
        }
        // Where even a short path does not fit, the first note is left out whole.
        for from in 0..kept.len() {
            for gap in [4, 2, 1] {
                let space = " ".repeat(gap);
                let tail: String = (kept[from..].iter())
                    .map(|note| format!("{space}{note}"))
                    .collect();
                let room = width.saturating_sub(cells(&tail));
                if room >= cells(path).min(4) {
                    return line(room, tail);
                }
            }
        }
        line(width, String::new())
    }

    /// The selected task alone, without its title.
    fn details(&self, row: &Row) -> Vec<Line<'static>> {
        let mut lines = Vec::new();
        for problem in own_problems(row) {
            lines.extend(self.problem(&problem));
        }
        match &row.facts.plan {
            Plan::Read(plan) if !plan.tasks.is_empty() => lines.extend(self.tasks(&plan.tasks)),
            _ => {
                let words = match row.progress {
                    Progress::Dash => "no plan".to_string(),
                    other => progress(other, &self.style),
                };
                lines.push(self.quiet(&format!("{:1$}{words}", "", self.mark())));
            }
        }
        lines.push(Line::default());
        lines.push(self.rail("Details", ""));
        let status = self.status(row, self.value_width());
        lines.push(self.entry("Status", status.into()));
        lines.push(self.entry("Flow", self.steps(&row.facts.state)));
        lines.push(self.entry("Spec", self.spec(row)));
        if let Plan::Read(plan) = &row.facts.plan {
            lines.push(self.entry("Plan", self.file(&plan.plan)));
            for other in &plan.others {
                lines.push(self.entry("Older", self.file(other)));
            }
        }
        lines.push(self.entry("Folder", self.folder(row)));
        let repos = row.facts.git.as_ref().map_or(&[][..], |git| &git.repos);
        if repos.len() > 1 {
            lines.push(Line::default());
            lines.push(self.rail("Repositories", &repos.len().to_string()));
            for repo in repos {
                lines.extend(self.repository(repo));
            }
        }
        if !row.facts.moves.is_empty() {
            lines.push(Line::default());
            lines.push(self.rail("Last flow moves", "newest first"));
            for entry in row.facts.moves.iter().rev() {
                let text = self.style.clean(entry);
                let text = text.replace("->", self.pick("\u{2192}", "->"));
                lines.push(self.quiet(&format!("{:1$}{text}", "", self.mark())));
            }
        }
        lines
    }

    /// One line per repository, or two when the notes do not fit beside the name.
    fn repository(&self, repo: &RepoGit) -> Vec<Line<'static>> {
        let name = format!("{:1$}{2}", "", self.mark(), self.style.clean(&repo.name));
        let branch = self.branch(repo);
        let unsaved = self.unsaved(repo.unsaved);
        let kept: Vec<&str> = [unsaved.as_str(), old(repo)]
            .into_iter()
            .filter(|note| !note.is_empty())
            .collect();
        let room = self.width.saturating_sub(cells(&name));
        let notes = self.notes(&branch, &kept, usize::MAX);
        if cells(&notes) <= room {
            return vec![vec![Span::raw(name), self.paint(SMOKE, notes)].into()];
        }
        let mut notes = self.notes(&branch, &kept, self.width);
        if cells(&notes) > self.width {
            notes = kept.join(" ");
        }
        vec![self.cut(&name, self.width).into(), self.quiet(&notes)]
    }

    /// Every task of the plan with its count.
    fn tasks(&self, tasks: &[PlanTask]) -> Vec<Line<'static>> {
        let glyphs = self.style.glyphs();
        let next = tasks
            .iter()
            .position(|task| task.status != TaskStatus::Done);
        let count = |task: &PlanTask| match task.total {
            0 => String::new(),
            total => format!("{}/{total}", task.done),
        };
        let widest = |text: &dyn Fn(&PlanTask) -> usize| tasks.iter().map(text).max().unwrap_or(0);
        let id = |task: &PlanTask| self.style.clean(&task.id);
        let title = |task: &PlanTask| self.style.clean(task.title.as_deref().unwrap_or_default());
        // `ok` needs a space after it where the indent is two cells.
        let marks = self.mark().max(cells(glyphs.ok) + 1);
        let mut counts = widest(&|task| cells(&count(task)));
        let mut ids = widest(&|task| cells(&id(task))).min(self.width / 3);
        let room = (self.width).saturating_sub(self.mark() + marks + 2 + 2 + counts);
        if ids > room {
            // A cut count reads as another number: the id gives way first, then the count.
            if room >= 4 {
                ids = room;
            } else {
                counts = 0;
            }
        }
        let taken = self.mark() + marks + ids + 2 + 2 + counts;
        let titles = widest(&|task| cells(&title(task))).min(self.width.saturating_sub(taken));
        let line = |(index, task): (usize, &PlanTask)| {
            let (tone, mark) = match task.status {
                TaskStatus::Done => (VOLT, glyphs.ok),
                TaskStatus::InProgress => (WARN, glyphs.here),
                TaskStatus::Todo if Some(index) == next => (WARN, glyphs.here),
                TaskStatus::Todo => (SMOKE, self.pick("\u{25cb}", "-")),
            };
            let name = format!("{}  ", self.fit(&id(task), ids));
            let count = match counts {
                0 => String::new(),
                _ => format!("  {:>counts$}", count(task)),
            };
            let mark = format!("{:1$}{mark:<marks$}", "", self.mark());
            Line::from(vec![
                self.paint(tone, mark),
                self.paint(SMOKE, name),
                Span::raw(self.fit(&title(task), titles)),
                self.paint(SMOKE, count),
            ])
        };
        tasks.iter().enumerate().map(line).collect()
    }

    /// The full text of a problem.
    pub(super) fn problem(&self, text: &str) -> Vec<Line<'static>> {
        let mark = self.mark();
        let lines = self.wrap(&self.style.clean(text), self.width - 2 * mark);
        let line = |(index, text): (usize, String)| {
            let glyph = if index == 0 {
                self.style.glyphs().warn
            } else {
                ""
            };
            let glyph = format!("{:mark$}{glyph:<mark$}", "");
            Line::from(vec![self.paint(WARN, glyph), Span::raw(text)])
        };
        lines.into_iter().enumerate().map(line).collect()
    }

    pub(super) fn paragraph(&self, text: &str) -> Vec<Line<'static>> {
        let indent = " ".repeat(self.mark());
        (self.wrap(text, self.width - self.mark()).into_iter())
            .map(|line| Line::raw(format!("{indent}{line}")))
            .collect()
    }

    /// The list without a row.
    fn nothing(&self, idle: usize) -> Vec<Line<'static>> {
        let mut lines = vec![self.rail("Tasks", "")];
        let bold = Look::new().add_modifier(Modifier::BOLD);
        let head = format!("{:1$}Nothing active", "", self.mark());
        lines.push(Span::styled(head, bold).into());
        lines.extend(match idle {
            0 => Vec::new(),
            1 => self.paragraph("1 folder is idle. Press a to show it."),
            _ => self.paragraph(&format!("{idle} folders are idle. Press a to show them.")),
        });
        lines.push(Line::default());
        lines.extend(self.how_folders_get_in());
        lines
    }
}

/// The problems of a row without its name.
fn own_problems(row: &Row) -> Vec<String> {
    let name = format!("{}: ", row.name);
    let own = |text: String| text.strip_prefix(&name).map(str::to_string).unwrap_or(text);
    row.problems().into_iter().map(own).collect()
}

/// `old` for a repository whose values are from before. Without any there is nothing to mark.
fn old(repo: &RepoGit) -> &'static str {
    let kept = repo.branch.is_some() || repo.unsaved.is_some();
    if repo.old && kept { "old" } else { "" }
}

/// ` +1` for a workspace with a second repository.
fn extra_repos(row: &Row) -> String {
    match row.extra_repos {
        0 => String::new(),
        more => format!(" +{more}"),
    }
}

fn push(lines: &mut [String], text: &str) {
    if let Some(line) = lines.last_mut() {
        line.push_str(text);
    }
}

fn graphemes(text: &str) -> Vec<String> {
    (Span::raw(text).styled_graphemes(Look::new()))
        .map(|part| part.symbol.to_string())
        .collect()
}

/// How many terminal cells `text` takes.
pub(super) fn cells(text: &str) -> usize {
    if text.is_ascii() {
        return text.len();
    }
    (Span::raw(text).styled_graphemes(Look::new()))
        .map(|part| usize::from(part.symbol.cell_width()))
        .sum()
}

#[cfg(test)]
pub(super) mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use ratatui_core::backend::TestBackend;
    use ratatui_core::buffer::Buffer;
    use ratatui_core::style::Color;
    use ratatui_core::terminal::Terminal;
    use vibe_spec::PlanProgress;

    use super::*;
    use crate::board::facts::{Facts, GitFacts, UNKNOWN};
    use crate::board::places::{Kind, Place};
    use crate::board::rows::board;

    pub(in crate::board) const NOW: u64 = 1_800_000_000;
    const MINUTE: u64 = 60;
    const DAY: u64 = 86_400;
    pub(in crate::board) const MONO: Style = Style {
        unicode: true,
        ..Style::PLAIN
    };
    const COLOUR: Style = Style {
        depth: Depth::TrueColor,
        ..MONO
    };

    /// A task in `/home/me/code/<folder>`, on a branch of its own name, with a clean checkout.
    fn task(group: &str, name: &str, state: &str, ago: u64) -> Facts {
        let path = PathBuf::from("/home/me/code").join(format!("{group}-{name}"));
        Facts {
            place: Place {
                path: path.clone(),
                kind: Kind::Checkout,
                group: group.to_string(),
                global_first: false,
            },
            state: state.to_string(),
            feature: Some(name.to_string()),
            moved: Some(NOW - ago),
            plan: Plan::None,
            design: None,
            plan_touched: None,
            design_touched: None,
            verdict: None,
            verdict_at: None,
            moves: Vec::new(),
            git: Some(GitFacts {
                repos: vec![repo(name, Some(name), Some(0))],
                ..GitFacts::default()
            }),
            problems: Vec::new(),
        }
    }

    fn repo(name: &str, branch: Option<&str>, unsaved: Option<usize>) -> RepoGit {
        RepoGit {
            name: name.to_string(),
            path: PathBuf::from("/home/me/code").join(name),
            branch: branch.map(str::to_string),
            unsaved,
            touched: None,
            old: false,
        }
    }

    fn old(repo: RepoGit) -> RepoGit {
        RepoGit { old: true, ..repo }
    }

    /// A plan of `(title, boxes done, boxes)`.
    fn plan(name: &str, tasks: &[(&str, usize, usize)]) -> Plan {
        let task = |(index, (title, done, total)): (usize, &(&str, usize, usize))| PlanTask {
            id: format!("Task {}", index + 1),
            title: Some(title.to_string()),
            status: match done {
                0 => TaskStatus::Todo,
                done if done == total => TaskStatus::Done,
                _ => TaskStatus::InProgress,
            },
            done: *done,
            total: *total,
        };
        Plan::Read(PlanProgress {
            plan: PathBuf::from(format!("/p/2026-12-20-{name}.md")),
            design: None,
            others: Vec::new(),
            tasks: tasks.iter().enumerate().map(task).collect(),
        })
    }

    const SEARCH: [(&str, usize, usize); 9] = [
        ("Index the notes", 5, 5),
        ("Split the text into words", 4, 4),
        ("Match a prefix", 3, 3),
        ("Read the filters", 6, 6),
        ("Rank results by date", 2, 6),
        ("Empty state", 0, 3),
        ("Show the matches", 0, 4),
        ("Open a result", 0, 2),
        ("Document the search", 0, 2),
    ];

    /// The five invented tasks of the design, and three idle folders.
    pub(in crate::board) fn invented() -> Vec<Facts> {
        let mut login = task("api", "login-fix", "feature.verify", 35 * MINUTE);
        login.place.path = PathBuf::from("/home/me/code/api-login");
        login.plan = plan("login-fix", &[("Step", 1, 1); 5]);
        login.design = Some(PathBuf::from("/p/2026-12-20-login-fix-design.md"));
        login.verdict = Some("passed".to_string());
        login.verdict_at = Some(NOW);
        login.git.as_mut().unwrap().repos[0].unsaved = Some(6);
        let mut billing = task("api", "billing", "feature.plan", 60 * MINUTE);
        billing.plan = plan("billing", &[("Step", 0, 1); 7]);
        let mut search = task("vibe", "search", "feature.impl", 2 * MINUTE);
        search.plan = plan("search", &SEARCH);
        search.design = Some(PathBuf::from("/p/2026-12-20-search-design.md"));
        search.moves = vec![
            "2026-12-24T09:12:00Z feature.design -> feature.plan".to_string(),
            "2026-12-24T11:40:00Z feature.plan -> feature.impl".to_string(),
        ];
        vec![
            login,
            billing,
            search,
            task("vibe", "typo", "quick.fix", 10 * MINUTE),
            task("vibe", "docs-pass", "feature.design", 16 * DAY),
            task("old", "a", "idle", DAY),
            task("old", "b", "idle", DAY),
            task("old", "c", "idle", DAY),
        ]
    }

    pub(in crate::board) fn shown(style: Style, facts: Vec<Facts>) -> View {
        let mut view = View::new(style, PathBuf::from("/home/me"));
        view.update(board(facts, Vec::new(), NOW, false));
        view
    }

    fn picture(view: &mut View, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| view.draw(frame, NOW)).unwrap();
        terminal.backend().buffer().clone()
    }

    /// The text of a frame, without the spaces at the end of a line.
    fn text(buffer: &Buffer) -> String {
        let area = buffer.area;
        let mut out = String::new();
        for y in area.y..area.bottom() {
            let mut line = String::new();
            let mut x = area.x;
            while x < area.right() {
                let symbol = buffer[(x, y)].symbol();
                line.push_str(symbol);
                x += symbol.cell_width().max(1);
            }
            out.push_str(line.trim_end());
            out.push('\n');
        }
        out
    }

    pub(in crate::board) fn frame(view: &mut View, width: u16, height: u16) -> String {
        text(&picture(view, width, height))
    }

    fn press(view: &mut View, keys: &[Key]) {
        for key in keys {
            view.key(*key);
        }
    }

    #[test]
    fn the_overview_matches_the_design() {
        let mut view = shown(MONO, invented());
        assert_eq!(
            frame(&mut view, 100, 30),
            r"
   ██      ██   vibe                                                                      5 tasks
    ██    ██    2 need you

   Tasks ────────────────────────────────────────────────────────────────────────────────── 1 / 5
      Task             Flow                  Plan                 Status
    api
   ›  login-fix        feature.verify        ████████  5/5        !  Approve ship
      billing          feature.plan          ░░░░░░░░  0/7        !  Approve plan
    vibe
      search           feature.impl          ███░░░░░  4/9        ~  Building · 2m
      typo             quick.fix             —                    ~  Fixing · 10m
      docs-pass        feature.design        no plan yet          =  Quiet 16d

   login-fix ──────────────────────────────────────────────────────────────────── changed 35m ago
      Flow    design ✓  plan ✓  build ✓  verify ›  wrap up
      Spec    2026-12-20-login-fix-design.md
      Next    all 5 tasks done
      Folder  ~/code/api-login    branch login-fix    6 unsaved files









   ──────────────────────────────────────────────────────────────────────────────────────────────
   ↑↓ Select  ↵ All steps  a Show idle (3)  ? Keys  q Quit
"
        );
        assert_eq!(
            frame(&mut view, 80, 24),
            r"
  ██      ██   vibe                                                    5 tasks
   ██    ██    2 need you

  Tasks ──────────────────────────────────────────────────────────────── 1 / 5
     Task           Flow                Plan               Status
   api
  ›  login-fix      feature.verify      ████████  5/5      !  Approve ship
     billing        feature.plan        ░░░░░░░░  0/7      !  Approve plan
   vibe
     search         feature.impl        ███░░░░░  4/9      ~  Building · 2m
     typo           quick.fix           —                  ~  Fixing · 10m
     docs-pass      feature.design      no plan yet        =  Quiet 16d

  login-fix ────────────────────────────────────────────────── changed 35m ago
     Flow    design ✓  plan ✓  build ✓  verify ›  wrap up
     Spec    2026-12-20-login-fix-design.md
     Next    all 5 tasks done
     Folder  ~/code/api-login    branch login-fix    6 unsaved files



  ────────────────────────────────────────────────────────────────────────────
  ↑↓ Select  ↵ All steps  a Show idle (3)  ? Keys  q Quit
"
        );
    }

    #[test]
    fn narrow_terminals_drop_logo_bar_and_flow() {
        let mut view = shown(MONO, invented());
        assert_eq!(
            frame(&mut view, 48, 18),
            r" vibe  2 need you                       5 tasks

 Tasks ────────────────────────────────── 1 / 5
   Task         Plan           Status
  api
 › login-fix    5/5            ! Approve ship
   billing      0/7            ! Approve plan
  vibe
   search       4/9            ~ Building · 2m
   typo         —              ~ Fixing · 10m
   docs-pass    no plan yet    = Quiet 16d

 login-fix ──────────────────── changed 35m ago
   Flow    verify, step 4 of 5
   Next    all 5 tasks done
   Folder  ~/code/api-login    6 unsaved files
 ──────────────────────────────────────────────
 ↑↓ Select  ↵ Steps  a Idle  ? Keys  q Quit
"
        );
        let middle = frame(&mut view, 60, 18);
        assert!(!middle.contains('\u{2588}'), "{middle}");
        assert!(middle.contains("feature.verify  5/5 "), "{middle}");
        let full = frame(&mut view, 72, 24);
        assert!(
            full.contains("\u{2588}\u{2588}      \u{2588}\u{2588}   vibe"),
            "{full}"
        );
        assert!(full.contains("feature.verify    \u{2588}"), "{full}");
    }

    #[test]
    fn a_tiny_terminal_says_so() {
        let mut view = shown(MONO, invented());
        for (width, height) in [(20, 4), (23, 24), (80, 4)] {
            assert_eq!(
                frame(&mut view, width, height).trim_end(),
                "Resize | q Quit"
            );
        }
        assert!(frame(&mut view, 24, 5).contains("\u{203a} login"));
    }

    #[test]
    fn ascii_frames_hold_only_ascii() {
        let mut facts = invented();
        facts[2].feature = Some("\u{e9}t\u{e9}".to_string());
        facts[3].git = None;
        let mut view = shown(Style::PLAIN, facts);
        let text = frame(&mut view, 80, 24);
        assert!(
            text.contains("  >  login-fix ") && text.contains("########  5/5"),
            "{text}"
        );
        for keys in [&[][..], &[Key::Down, Key::Down], &[Key::Open], &[Key::Help]] {
            press(&mut view, keys);
            for (width, height) in [(20, 4), (30, 12), (48, 18), (80, 60)] {
                let text = frame(&mut view, width, height);
                assert!(text.is_ascii(), "{text}");
            }
        }
    }

    #[test]
    fn without_colour_every_cell_uses_the_terminal_colours() {
        let mut view = shown(MONO, invented());
        for keys in [&[][..], &[Key::Open], &[Key::Help]] {
            press(&mut view, keys);
            for cell in picture(&mut view, 80, 40).content() {
                assert_eq!((cell.fg, cell.bg), (Color::Reset, Color::Reset));
            }
        }
        let list = picture(&mut shown(MONO, invented()), 80, 24);
        let row = list
            .content()
            .iter()
            .filter(|cell| cell.modifier.contains(Modifier::REVERSED));
        assert_eq!(
            row.count(),
            76,
            "the selected row is visible without colour"
        );
    }

    #[test]
    fn no_text_has_the_colour_of_its_background() {
        for depth in [Depth::Ansi16, Depth::Ansi256, Depth::TrueColor] {
            let mut view = shown(Style { depth, ..MONO }, invented());
            for _ in 0..5 {
                let list = picture(&mut view, 80, 24);
                let same = (list.content().iter())
                    .find(|cell| cell.bg != Color::Reset && cell.fg == cell.bg);
                assert_eq!(same, None, "{depth:?}");
                view.key(Key::Down);
            }
        }
    }

    #[test]
    fn colours_follow_the_status() {
        let list = picture(&mut shown(COLOUR, invented()), 80, 24);
        let of = |word: &str| {
            let lines = text(&list);
            let y = lines.lines().position(|line| line.contains(word)).unwrap();
            let line: Vec<_> = (0..80).map(|x| list[(x, y as u16)].symbol()).collect();
            let start = word.chars().next().unwrap().to_string();
            let x = line.iter().rposition(|symbol| *symbol == start).unwrap();
            list[(x as u16, y as u16)].fg
        };
        assert_eq!(of("Approve plan"), COLOUR.color(WARN));
        assert_eq!(of("Building"), COLOUR.color(VOLT));
        assert_eq!(of("Quiet"), COLOUR.color(SMOKE));
    }

    #[test]
    fn the_selection_follows_its_folder_when_rows_move() {
        let mut view = shown(MONO, invented());
        press(&mut view, &[Key::Down, Key::Down, Key::Down]);
        assert!(frame(&mut view, 80, 24).contains("\u{203a}  typo"));
        let mut facts = invented();
        facts[2].state = UNKNOWN.to_string();
        facts.remove(0);
        facts.insert(0, task("new", "first", UNKNOWN, 1));
        view.update(board(facts.clone(), Vec::new(), NOW, false));
        let text = frame(&mut view, 80, 24);
        assert!(text.contains("\u{203a}  typo"), "{text}");
        assert!(text.contains("  typo \u{2500}"), "{text}");
        press(&mut view, &[Key::Open]);
        facts.retain(|facts| facts.feature.as_deref() != Some("typo"));
        view.update(board(facts, Vec::new(), NOW, false));
        let text = frame(&mut view, 80, 24);
        assert!(text.contains("Tasks \u{2500}"), "the list is back: {text}");
        assert!(text.contains(" \u{203a}  "), "a row is selected: {text}");
    }

    #[test]
    fn the_marker_stays_on_top_until_the_first_key() {
        let mut view = shown(MONO, invented());
        assert!(frame(&mut view, 80, 24).contains("\u{203a}  login-fix"));
        let mut facts = invented();
        facts.push(task("new", "first", "feature.verify", 1));
        facts[8].verdict = Some("passed".to_string());
        facts[8].verdict_at = Some(NOW);
        view.update(board(facts.clone(), Vec::new(), NOW, false));
        let text = frame(&mut view, 80, 24);
        assert!(text.contains("\u{203a}  first"), "{text}");
        press(&mut view, &[Key::Back]);
        view.update(board(invented(), Vec::new(), NOW, false));
        view.update(board(facts, Vec::new(), NOW, false));
        press(&mut view, &[Key::Down]);
        view.update(board(invented(), Vec::new(), NOW, false));
        let text = frame(&mut view, 80, 24);
        assert!(!text.contains("\u{203a}  first"), "{text}");
    }

    #[test]
    fn a_line_says_how_long_nothing_was_updated() {
        const LINE_80: &str = "! Not updated for 30s.";
        let mut early = View::new(MONO, PathBuf::new());
        early.not_updated(Some(30));
        let text = frame(&mut early, 80, 24);
        assert!(
            text.contains("Reading the folders") && text.contains(LINE_80),
            "{text}"
        );
        let mut view = shown(MONO, invented());
        view.not_updated(Some(30));
        for (width, height) in [(80, 24), (48, 18), (24, 5)] {
            let text = frame(&mut view, width, height);
            assert!(
                text.contains("! Not updated for 30s"),
                "{width}x{height}: {text}"
            );
            assert!(text.contains("q Quit"), "{width}x{height}: {text}");
        }
        press(&mut view, &[Key::Open]);
        assert!(frame(&mut view, 80, 24).contains(LINE_80));
        assert!(!frame(&mut view, 80, 24).contains("does not answer"));
        view.not_updated(None);
        assert!(!frame(&mut view, 80, 24).contains("Not updated"));
    }

    #[test]
    fn a_problem_of_no_row_keeps_the_header_from_saying_that_all_is_well() {
        let facts = vec![task("api", "typo", "quick.fix", 60)];
        let mut view = View::new(MONO, PathBuf::new());
        view.update(board(facts.clone(), Vec::new(), NOW, false));
        assert!(frame(&mut view, 80, 24).contains("nothing needs you"));
        view.update(board(
            facts,
            vec!["registry: broken".to_string()],
            NOW,
            false,
        ));
        assert!(!frame(&mut view, 80, 24).contains("nothing needs you"));
    }

    #[test]
    fn a_long_problem_keeps_its_message_and_points_to_the_help() {
        let long = format!(
            "/home/me/{}/api: git gave no answer within 1s",
            "deep/".repeat(30)
        );
        let show = |problems: Vec<String>| {
            let mut view = View::new(MONO, PathBuf::new());
            view.update(board(invented(), problems, NOW, false));
            frame(&mut view, 80, 24)
        };
        let one = show(vec![long.clone()]);
        assert!(
            one.contains("\u{2026}/deep/")
                && one.contains("/api: git gave no answer within 1s  ? for all"),
            "{one}"
        );
        let two = show(vec![long, "registry: broken".to_string()]);
        assert!(two.contains("within 1s  +1, ? for all"), "{two}");
        let short = show(vec!["registry: broken".to_string()]);
        assert!(!short.contains("for all"), "{short}");
    }

    #[test]
    fn the_selected_row_stays_visible() {
        let facts = (0..60)
            .map(|n| {
                task(
                    &format!("group{}", n / 7),
                    &format!("task-{n:02}"),
                    "feature.impl",
                    60 + n,
                )
            })
            .collect();
        let mut view = shown(MONO, facts);
        let check = |view: &mut View, name: &str| {
            let text = frame(view, 80, 24);
            assert!(
                text.contains(&format!("\u{203a}  {name} ")),
                "{name}: {text}"
            );
            let group = name[5..].parse::<u32>().unwrap() / 7;
            assert!(text.contains(&format!(" group{group}\n")), "{name}: {text}");
        };
        for n in 0..60 {
            check(&mut view, &format!("task-{n:02}"));
            view.key(Key::Down);
        }
        check(&mut view, "task-59");
        for n in (0..59).rev() {
            view.key(Key::Up);
            check(&mut view, &format!("task-{n:02}"));
        }
        let before = frame(&mut view, 80, 24);
        view.key(Key::PageDown);
        let selected = view.row().unwrap().name.clone();
        assert!(
            selected.as_str() > "task-08" && before.contains(&selected),
            "{before}"
        );
        check(&mut view, &selected);
        view.key(Key::PageUp);
        check(&mut view, "task-00");
        view.key(Key::End);
        check(&mut view, "task-59");
        view.key(Key::Home);
        check(&mut view, "task-00");
    }

    #[test]
    fn the_details_give_up_space_before_the_list() {
        let mut view = shown(MONO, invented());
        let text = frame(&mut view, 80, 16);
        assert!(text.contains("docs-pass"), "{text}");
        assert!(!text.contains("Next"), "{text}");
        let text = frame(&mut view, 80, 19);
        assert!(
            text.contains("docs-pass") && text.contains("Next"),
            "{text}"
        );
        assert!(!text.contains("Spec"), "{text}");
    }

    #[test]
    fn long_and_wide_names_keep_the_columns_aligned() {
        let long = "x".repeat(60);
        let wide = "\u{65e5}\u{672c}\u{8a9e}-\u{30bf}\u{30b9}\u{30af}";
        let marked = "\u{ff76}\u{ff9e}";
        for (style, cut) in [(MONO, '\u{2026}'), (Style::PLAIN, '~')] {
            for (width, height) in [(48, 18), (80, 24), (100, 30)] {
                let facts = vec![
                    task("api", &long, "feature.impl", 60),
                    task("api", wide, "feature.impl", 120),
                    task("api", "short", "feature.impl", 180),
                    task("api", &wide.repeat(6), "feature.impl", 240),
                    task("api", &marked.repeat(5), "feature.impl", 300),
                    task("api", &marked.repeat(40), "feature.impl", 360),
                ];
                let picture = picture(&mut shown(style, facts), width, height);
                let at = |y: u16| {
                    (0..width)
                        .filter(|x| picture[(*x, y)].symbol() == "~")
                        .next_back()
                };
                let columns: Vec<u16> = (0..height)
                    .filter(|y| {
                        let line: String = (0..width).map(|x| picture[(x, *y)].symbol()).collect();
                        line.contains("Building")
                    })
                    .filter_map(at)
                    .collect();
                assert_eq!(columns.len(), 6);
                assert!(columns.iter().all(|x| *x == columns[0]), "{columns:?}");
                assert!(
                    text(&picture).contains(&format!("x{cut} ")),
                    "{}",
                    text(&picture)
                );
                if style.unicode {
                    let whole = format!("  {} ", marked.repeat(5));
                    assert!(text(&picture).contains(&whole), "{}", text(&picture));
                }
            }
        }
    }

    #[test]
    fn a_cut_path_keeps_its_end() {
        let mut facts = task("api", "login", "feature.impl", 60);
        facts.place.path = PathBuf::from("/home/me/a/very/long/way/down/to/the/code/api-login");
        let mut view = shown(MONO, vec![facts.clone()]);
        let text = frame(&mut view, 48, 18);
        assert!(
            text.contains("Folder  \u{2026}/code/api-login    no unsaved files"),
            "{text}"
        );
        assert!(frame(&mut view, 100, 30).contains("~/a/very/long/way/down"));
        facts.place.path = PathBuf::from("/home/me");
        assert!(frame(&mut shown(MONO, vec![facts.clone()]), 80, 24).contains("Folder  ~  "));
        facts.place.path = PathBuf::from("/home/melissa/x");
        assert!(frame(&mut shown(MONO, vec![facts]), 80, 24).contains("Folder  /home/melissa/x"));
    }

    #[test]
    fn a_path_cut_in_ascii_does_not_look_like_the_home_folder() {
        let mut facts = task("api", "login", "feature.impl", 60);
        facts.place.path = PathBuf::from("/srv/very/long/way/down/to/the/code/api");
        let text = frame(&mut shown(Style::PLAIN, vec![facts]), 48, 18);
        assert!(text.contains("Folder  .../the/code/api    no"), "{text}");

        let problem = "/srv/very/long/way/down/to/the/store/workspaces.json: not valid";
        let mut view = View::new(Style::PLAIN, PathBuf::from("/home/me"));
        view.update(board(invented(), vec![problem.to_string()], NOW, false));
        let text = frame(&mut view, 48, 18);
        let line = text
            .lines()
            .find(|line| line.contains("not valid"))
            .unwrap();
        assert!(line.contains(" .../"), "{text}");
        assert!(!line.contains('~'), "{text}");
    }

    #[test]
    fn details_list_every_plan_task_and_scroll() {
        let mut view = shown(MONO, invented());
        press(&mut view, &[Key::Down, Key::Down, Key::Open]);
        assert_eq!(
            frame(&mut view, 80, 24),
            r"
  ██      ██   vibe                                                    5 tasks
   ██    ██    2 need you

  search ────────────────────────────────────────────────────── changed 2m ago
     ✓  Task 1  Index the notes            5/5
     ✓  Task 2  Split the text into words  4/4
     ✓  Task 3  Match a prefix             3/3
     ✓  Task 4  Read the filters           6/6
     ›  Task 5  Rank results by date       2/6
     ○  Task 6  Empty state                0/3
     ○  Task 7  Show the matches           0/4
     ○  Task 8  Open a result              0/2
     ○  Task 9  Document the search        0/2

  Details ────────────────────────────────────────────────────────────────────
     Status  ~  Building · 2m
     Flow    design ✓  plan ✓  build ›  verify  wrap up
     Spec    2026-12-20-search-design.md
     Plan    2026-12-20-search.md
     Folder  ~/code/vibe-search    branch search    no unsaved files

  ────────────────────────────────────────────────────────────────────────────
  Esc Back  ↑↓ Other task  PgUp PgDn Scroll  ? Keys  q Quit          1-17 / 20
"
        );
        view.key(Key::End);
        let end = frame(&mut view, 80, 24);
        assert!(
            end.contains("feature.design \u{2192} feature.plan"),
            "{end}"
        );
        assert!(
            end.contains("search \u{2500}") && !end.contains("Task 1 "),
            "{end}"
        );
        view.key(Key::PageUp);
        assert!(frame(&mut view, 80, 24).contains("Task 1 "));
        press(&mut view, &[Key::PageDown, Key::Down]);
        assert!(
            frame(&mut view, 80, 24).contains("typo \u{2500}"),
            "another task"
        );
        view.key(Key::Back);
        assert!(frame(&mut view, 80, 24).contains("\u{203a}  typo"));
    }

    #[test]
    fn a_narrow_ascii_mark_stays_apart_from_the_task() {
        let mut view = shown(Style::PLAIN, invented());
        press(&mut view, &[Key::Down, Key::Down, Key::Open]);
        for width in [40, 59] {
            let text = frame(&mut view, width, 30);
            assert!(text.contains(" ok Task 1  "), "{text}");
            assert!(text.contains(" >  Task 5  "), "{text}");
        }
    }

    #[test]
    fn a_count_is_shown_whole_or_not_at_all() {
        let mut facts = task("api", "big", "feature.impl", 60);
        facts.plan = plan("big", &[("Only", 1_234_567, 1_234_567)]);
        let mut view = shown(MONO, vec![facts]);
        view.key(Key::Open);
        for width in 24..=60 {
            let text = frame(&mut view, width, 30);
            let line = text.lines().find(|line| line.contains('\u{2713}')).unwrap();
            assert!(line.contains("Ta"), "{width}: {line}");
            let whole = line.ends_with(" 1234567/1234567");
            assert!(whole || !line.contains("123"), "{width}: {line}");
        }
        assert!(!frame(&mut view, 24, 30).contains("1234567/"));
        assert!(frame(&mut view, 27, 30).contains("1234567/1234567"));
    }

    #[test]
    fn details_show_repositories_older_plans_and_whole_problems() {
        let mut facts = task("api", "big", "feature.impl", 60);
        facts.git = Some(GitFacts {
            repos: vec![
                repo("api", Some("task/big"), Some(2)),
                old(repo("web", None, Some(1))),
                old(repo("docs", None, None)),
            ],
            old: true,
            ..GitFacts::default()
        });
        facts.plan = plan("big", &[("Only", 0, 1)]);
        if let Plan::Read(plan) = &mut facts.plan {
            plan.others = vec![PathBuf::from("/p/2026-11-01-big.md")];
        }
        facts.problems = vec![format!("{} end", "a long problem ".repeat(12))];
        let mut view = shown(MONO, vec![facts]);
        view.key(Key::Open);
        let text = frame(&mut view, 80, 60);
        for want in [
            "a long problem end\n",
            "Older   2026-11-01-big.md",
            "3 repositories    \u{2026} unsaved files    old",
            "api    branch task/big    2 unsaved files\n",
            "web    no branch    1 unsaved file    old\n",
            "docs    branch \u{2026}    \u{2026} unsaved files\n",
        ] {
            assert!(text.contains(want), "{want}: {text}");
        }
        assert!(!text.contains("big: a long"), "{text}");
        assert!(
            !text.contains("changed"),
            "an old answer hides no newer change: {text}"
        );
    }

    #[test]
    fn facts_that_git_has_not_given_are_marked() {
        let mut facts = task("api", "login", "feature.impl", 60);
        facts.git = None;
        let text = frame(&mut shown(MONO, vec![facts.clone()]), 80, 24);
        assert!(
            text.contains("branch \u{2026}    \u{2026} unsaved files"),
            "{text}"
        );
        assert!(
            text.contains("~  Building\n") && !text.contains("changed"),
            "{text}"
        );
        let ascii = frame(&mut shown(Style::PLAIN, vec![facts.clone()]), 80, 24);
        assert!(ascii.contains("branch ...    ... unsaved files"), "{ascii}");
        facts.git = Some(GitFacts::default());
        let text = frame(&mut shown(MONO, vec![facts.clone()]), 80, 24);
        assert!(text.contains("Folder  ~/code/api-login\n"), "{text}");
        facts.git = Some(GitFacts {
            old: true,
            times_missing: true,
            ..GitFacts::default()
        });
        let mut view = shown(MONO, vec![facts]);
        for keys in [&[][..], &[Key::Open]] {
            press(&mut view, keys);
            let text = frame(&mut view, 80, 24);
            assert!(
                text.contains("api-login    branch \u{2026}    \u{2026} unsaved files\n"),
                "Git never answered: {text}"
            );
        }
    }

    #[test]
    fn values_that_git_gave_before_say_old() {
        let mut facts = task("api", "login", "feature.impl", 60);
        let kept = |repo: RepoGit| {
            Some(GitFacts {
                repos: vec![old(repo)],
                old: true,
                ..GitFacts::default()
            })
        };
        facts.git = kept(repo("api", Some("login"), Some(0)));
        let text = frame(&mut shown(MONO, vec![facts.clone()]), 80, 24);
        assert!(
            text.contains("branch login    no unsaved files    old\n"),
            "{text}"
        );
        facts.git = kept(repo("api", None, None));
        let text = frame(&mut shown(MONO, vec![facts]), 80, 24);
        assert!(
            text.contains("branch \u{2026}    \u{2026} unsaved files\n"),
            "{text}"
        );
    }

    #[test]
    fn a_narrow_git_line_keeps_the_count_and_old() {
        let branch = format!("{}/the-tail", "x".repeat(51));
        let many = repo("api", Some(&branch), Some(1234));
        for (stale, repos) in [(false, 1), (true, 1), (false, 2), (true, 2)] {
            let one = if stale {
                old(many.clone())
            } else {
                many.clone()
            };
            let mut facts = task("api", "login", "feature.impl", 60);
            facts.git = Some(GitFacts {
                repos: vec![one; repos],
                old: stale,
                ..GitFacts::default()
            });
            for width in [40, 48, 80] {
                let mut view = shown(MONO, vec![facts.clone()]);
                for keys in [&[][..], &[Key::Open]] {
                    press(&mut view, keys);
                    let text = frame(&mut view, width, 40);
                    let counted: Vec<_> = (text.lines())
                        .filter(|line| line.contains("unsaved"))
                        .collect();
                    let lines = if keys.is_empty() || repos == 1 { 1 } else { 3 };
                    assert_eq!(counted.len(), lines, "{width}: {text}");
                    for line in counted {
                        let count = line.contains("1234 unsaved files")
                            || line.contains("2468 unsaved files");
                        assert!(count, "{width}: {text}");
                        assert_eq!(line.ends_with(" old"), stale, "{width}: {text}");
                    }
                    if width == 80 && repos == 1 {
                        assert!(text.contains("the-tail    1234"), "{text}");
                        assert!(text.contains("branch \u{2026}"), "{text}");
                    }
                }
            }
        }
    }

    #[test]
    fn nothing_needs_you_waits_for_git() {
        let header = |plan: Plan, git: bool| {
            let mut facts = task("api", "billing", "feature.plan", MINUTE);
            facts.plan = plan;
            if !git {
                facts.git = None;
            }
            frame(&mut shown(MONO, vec![facts]), 80, 24)
        };
        for waiting in [plan("billing", &[("Step", 0, 1)]), Plan::InStore] {
            let text = header(waiting.clone(), false);
            assert!(!text.contains("need"), "{text}");
            let text = header(waiting, true);
            assert!(text.contains("nothing needs you"), "{text}");
        }
        let text = header(Plan::None, false);
        assert!(text.contains("nothing needs you"), "{text}");
    }

    #[test]
    fn an_earlier_verdict_is_not_shown() {
        let mut facts = invented().remove(0);
        facts.verdict_at = Some(NOW - DAY);
        let mut view = shown(MONO, vec![facts]);
        for keys in [&[][..], &[Key::Open]] {
            press(&mut view, keys);
            let text = frame(&mut view, 80, 24);
            assert!(text.contains("Reviewing \u{b7} 35m"), "{text}");
            assert!(
                !text.contains("passed") && !text.contains("Approve"),
                "{text}"
            );
        }
    }

    #[test]
    fn an_empty_board_explains_itself() {
        let mut view = View::new(MONO, PathBuf::new());
        let text = frame(&mut view, 80, 24);
        assert!(
            text.contains("Reading the folders") && !text.contains("Nothing"),
            "{text}"
        );
        let idle = invented().split_off(5);
        view.update(board(
            idle,
            vec!["registry: broken".to_string()],
            NOW,
            false,
        ));
        let text = frame(&mut view, 80, 24);
        for want in [
            "0 tasks",
            "Nothing active",
            "3 folders are idle. Press a to show them.",
            "A missing folder appears after its next flow move.",
            "!  registry: broken",
            "a Show idle (3)",
        ] {
            assert!(text.contains(want), "{want}: {text}");
        }
        assert!(!text.contains("needs you"), "{text}");
    }

    #[test]
    fn idle_folders_show_on_request() {
        let mut view = shown(MONO, invented());
        assert_eq!(view.key(Key::ToggleIdle), Effect::ShowIdle(true));
        view.update(board(invented(), Vec::new(), NOW, true));
        let text = frame(&mut view, 80, 30);
        assert!(
            text.contains("a Hide idle") && text.contains("1 / 8"),
            "{text}"
        );
        assert!(
            text.contains("5 tasks"),
            "an idle folder is no task: {text}"
        );
        assert_eq!(view.key(Key::ToggleIdle), Effect::ShowIdle(false));
    }

    #[test]
    fn keys_ask_for_what_the_view_cannot_do() {
        let mut view = shown(MONO, invented());
        for keys in [&[][..], &[Key::Open], &[Key::Help]] {
            press(&mut view, keys);
            assert_eq!(view.key(Key::Quit), Effect::Quit);
            assert_eq!(view.key(Key::Refresh), Effect::Refresh);
        }
        assert_eq!(view.key(Key::ToggleIdle), Effect::None);
        view.key(Key::Back);
        assert!(
            frame(&mut view, 80, 24).contains("Details \u{2500}"),
            "back to the details"
        );
        view.key(Key::Back);
        assert!(frame(&mut view, 80, 24).contains("Tasks \u{2500}"));
    }

    #[test]
    fn control_characters_never_reach_the_terminal() {
        let odd = "a\u{1b}[2J\u{7}\u{202e}b";
        let mut facts = task(odd, odd, "feature.impl", 60);
        facts.state = format!("feature.{odd}");
        facts.design = Some(PathBuf::from(odd));
        facts.plan = plan(odd, &[(odd, 0, 1), (odd, 1, 1)]);
        facts.moves = vec![odd.to_string()];
        facts.problems = vec![odd.to_string()];
        facts
            .git
            .as_mut()
            .unwrap()
            .repos
            .push(repo(odd, Some(odd), None));
        for style in [MONO, Style::PLAIN] {
            let mut view = View::new(style, PathBuf::new());
            view.update(board(
                vec![facts.clone()],
                vec![odd.to_string()],
                NOW,
                false,
            ));
            for keys in [&[][..], &[Key::Open], &[Key::Help]] {
                press(&mut view, keys);
                let text = frame(&mut view, 120, 60);
                assert!(text.contains("a\\u{1b}[2J\\u{7}\\u{202e}b"), "{text}");
                let bad = |c: char| (c.is_control() && c != '\n') || c == '\u{202e}';
                assert!(!text.contains(bad), "{text:?}");
            }
        }
    }

    /// Draws the page behind `keys` at every size, in colour and in ASCII by turns.
    fn draw_every_size(board: &Board, keys: &[Key]) {
        let mut views = [COLOUR, Style::PLAIN].map(|style| {
            let mut view = View::new(style, PathBuf::from("/home/me"));
            frame(&mut view, 24, 5);
            view.update(board.clone());
            view.not_updated(style.unicode.then_some(30));
            press(&mut view, keys);
            view
        });
        for width in 1..=120 {
            for height in 1..=40 {
                let view = &mut views[usize::from((width + height) % 2)];
                let text = frame(view, width, height);
                let tiny = width < 24 || height < 5;
                let last = if tiny { "R" } else { "q Quit" };
                assert!(text.contains(last), "{width}x{height}: {text}");
                if keys.is_empty() && !tiny {
                    let here = view.style.glyphs().here;
                    let mut lines = text.lines();
                    let selected = lines.any(|line| line.trim_start().starts_with(here));
                    assert!(selected, "{width}x{height}: {text}");
                }
            }
        }
    }

    #[test]
    fn every_size_can_be_drawn() {
        let mut facts = invented();
        facts.push(task("api", &"\u{65e5}\u{672c}".repeat(30), UNKNOWN, 5));
        facts[1].problems = vec!["\u{8a9e}".repeat(90)];
        let board = board(facts, vec!["\u{8a9e}".repeat(90); 2], NOW, false);
        std::thread::scope(|scope| {
            for keys in [&[][..], &[Key::Down, Key::Open], &[Key::Help]] {
                let board = &board;
                scope.spawn(move || draw_every_size(board, keys));
            }
        });
    }
}
