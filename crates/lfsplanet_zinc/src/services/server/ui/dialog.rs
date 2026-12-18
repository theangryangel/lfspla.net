//! Zinc's shared dialog shell and table layout: one light-grey LFS panel
//! (visible day and night) with 5-unit rows and dark header/zebra/
//! control bands.

use insim::insim::BtnStyle;
use insim_extra::ui::{self, Node};

use super::BUTTON_HEIGHT;

const PAD: u16 = 1;
const TITLE_HEIGHT: u16 = BUTTON_HEIGHT;
const HEADER_HEIGHT: u16 = LINE_HEIGHT;
const LINE_HEIGHT: u16 = BUTTON_HEIGHT;
const CONTROL_HEIGHT: u16 = BUTTON_HEIGHT;
const PAGE_WIDTH: u16 = 14;
const BACK_WIDTH: u16 = 6;
const CLOSE_WIDTH: u16 = 14;
const ARROW_WIDTH: u16 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::services::server) enum Align {
    Left,
    Center,
    Right,
}

impl Align {
    fn apply(self, style: BtnStyle) -> BtnStyle {
        match self {
            Self::Left => style.align_left(),
            Self::Center => style,
            Self::Right => style.align_right(),
        }
    }
}

pub(in crate::services::server) fn inner_width(width: u16) -> u16 {
    width.saturating_sub(2 * PAD)
}

pub(in crate::services::server) fn auto_width(
    title: &str,
    lines: impl IntoIterator<Item = impl AsRef<str>>,
) -> u16 {
    let preferred = lines
        .into_iter()
        .map(|s| preferred_width(s.as_ref()))
        .chain([visible_len(title).saturating_mul(2)])
        .max()
        .unwrap_or(0);
    u16::try_from(preferred.saturating_add(usize::from(2 * PAD)))
        .unwrap_or(112)
        .clamp(64, 112)
}

/// Clamp `page` into `0..pages`, returning `(clamped_page, pages)` with `pages >= 1`.
pub(in crate::services::server) fn paginate(
    total: usize,
    per_page: usize,
    page: usize,
) -> (usize, usize) {
    let pages = total.div_ceil(per_page).max(1);
    (page.min(pages - 1), pages)
}

// Leave horizontal room for text at common widescreen ratios.
// LFS otherwise compresses long button labels to fit, making dense tables tiny.
pub(in crate::services::server) fn text_capacity(width: u16) -> usize {
    usize::from(width) * 4 / 5
}

fn preferred_width(text: &str) -> usize {
    visible_len(text).saturating_mul(5).div_ceil(4)
}

pub(in crate::services::server) fn text_style() -> BtnStyle {
    BtnStyle::default().white().align_left()
}

fn table_header_style() -> BtnStyle {
    BtnStyle::default().yellow()
}

fn control_style() -> BtnStyle {
    BtnStyle::default().dark().white()
}

fn primary_control_style() -> BtnStyle {
    BtnStyle::default().dark().green()
}

/// Wrap by visible characters, keeping LFS colour codes attached and carrying
/// the current colour onto subsequent buttons. Split oversized words too.
pub(in crate::services::server) fn wrap(text: &str, capacity: usize) -> Vec<String> {
    let capacity = capacity.max(1);
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut count = 0;
    let mut colour: Option<char> = None;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '^' && chars.peek().is_some_and(char::is_ascii_digit) {
            let code = chars.next().unwrap();
            line.push(ch);
            line.push(code);
            colour = Some(code);
            continue;
        }
        if ch == '\n' || count == capacity {
            // Prefer a word boundary when it doesn't leave most of the line empty.
            let split = if ch != '\n' && !ch.is_whitespace() {
                line.rfind(' ').filter(|&at| at >= line.len() / 2)
            } else {
                None
            };
            if let Some(at) = split {
                let tail = line.split_off(at + 1);
                line.pop();
                // Recompute the colour at the split, rather than using a colour
                // introduced by the word that moves to the next line.
                let next_colour = active_colour(&line);
                lines.push(line);
                line = String::with_capacity(tail.len() + 2);
                if let Some(code) = next_colour {
                    line.push('^');
                    line.push(code);
                }
                line.push_str(&tail);
                count = visible_len(&tail);
            } else {
                lines.push(std::mem::take(&mut line));
                if let Some(code) = colour {
                    line.push('^');
                    line.push(code);
                }
                count = 0;
            }
            if ch == '\n' || (count == 0 && ch.is_whitespace()) {
                continue;
            }
        }
        line.push(ch);
        count += 1;
    }
    if count > 0 || lines.is_empty() {
        lines.push(line);
    }
    lines
}

fn active_colour(text: &str) -> Option<char> {
    let mut colour = None;
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '^'
            && let Some(code) = chars.next()
            && code.is_ascii_digit()
        {
            colour = Some(code);
        }
    }
    colour
}

fn visible_len(text: &str) -> usize {
    let mut chars = text.chars().peekable();
    let mut length = 0;
    while let Some(ch) = chars.next() {
        if ch == '^' && chars.peek().is_some_and(char::is_ascii_digit) {
            chars.next();
        } else {
            length += 1;
        }
    }
    length
}

/// Dark-backed table header strip with per-column alignment.
pub(in crate::services::server) fn table_header<M>(cells: &[(u16, Align, &str)]) -> Node<M> {
    let total_width: u16 = cells.iter().map(|&(w, _, _)| w).sum();
    let mut row = ui::background(BtnStyle::default().dark())
        .w(total_width)
        .h(HEADER_HEIGHT)
        .flex()
        .flex_row();
    for &(width, align, text) in cells {
        row = row.with_child(
            ui::text(text, align.apply(table_header_style()))
                .w(width)
                .h(HEADER_HEIGHT)
                .flex_shrink(0),
        );
    }
    row
}

/// Compact zebra-striped table row: odd rows paint a full-width dark band,
/// even rows stay transparent over the light dialog panel.
pub(in crate::services::server) fn table_row<M>(
    row_index: usize,
    cells: &[(u16, Align, &str)],
) -> Node<M> {
    let styled: Vec<_> = cells
        .iter()
        .map(|&(width, align, text)| (width, align, text, BtnStyle::default().white()))
        .collect();
    table_row_styled(row_index, &styled)
}

/// Zebra-striped table row with per-cell text colours (e.g. muted label + bright value).
pub(in crate::services::server) fn table_row_styled<M>(
    row_index: usize,
    cells: &[(u16, Align, &str, BtnStyle)],
) -> Node<M> {
    let wrapped: Vec<(u16, Align, BtnStyle, Vec<String>)> = cells
        .iter()
        .map(|&(width, align, text, style)| (width, align, style, wrap(text, text_capacity(width))))
        .collect();
    let height = wrapped
        .iter()
        .map(|(_, _, _, lines)| {
            u16::try_from(lines.len())
                .unwrap_or(u16::MAX)
                .saturating_mul(LINE_HEIGHT)
        })
        .max()
        .unwrap_or(LINE_HEIGHT)
        .max(LINE_HEIGHT);
    let total_width: u16 = cells.iter().map(|&(w, _, _, _)| w).sum();
    let mut row = if row_index % 2 == 1 {
        ui::background(BtnStyle::default().dark())
            .w(total_width)
            .h(height)
            .flex()
            .flex_row()
    } else {
        ui::row([]).w(total_width).h(height)
    };
    for (width, align, style, lines) in wrapped {
        let styled = align.apply(style);
        let cell = ui::col(
            lines
                .into_iter()
                .map(|line| ui::text(line, styled).w(width).h(LINE_HEIGHT)),
        )
        .w(width)
        .flex_shrink(0);
        row = row.with_child(cell);
    }
    row
}

/// Width may be chosen for a table, or inferred from text and bounded for
/// readability. Height follows the content. The completed panel is centred.
pub(in crate::services::server) struct Dialog<M> {
    title: String,
    width: Option<u16>,
    back: Option<M>,
    close: Option<M>,
    body: Vec<Body<M>>,
    footer: Vec<(String, M)>,
    pagination: Option<Pagination<M>>,
}

struct Pagination<M> {
    label: String,
    prev: Node<M>,
    next: Node<M>,
}

enum Body<M> {
    Text(String),
    RawLine(String),
    Choice(String, M),
    Child(Box<Node<M>>),
}

impl<M> Dialog<M> {
    pub(in crate::services::server) fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            width: None,
            back: None,
            close: None,
            body: Vec::new(),
            footer: Vec::new(),
            pagination: None,
        }
    }

    pub(in crate::services::server) fn back(mut self, msg: M) -> Self {
        self.back = Some(msg);
        self
    }

    pub(in crate::services::server) fn close(mut self, msg: M) -> Self {
        self.close = Some(msg);
        self
    }

    pub(in crate::services::server) fn width(mut self, width: u16) -> Self {
        self.width = Some(width.clamp(48, 184));
        self
    }

    pub(in crate::services::server) fn line(mut self, text: impl Into<String>) -> Self {
        self.body.push(Body::Text(text.into()));
        self
    }

    /// Append a line that has already been wrapped to fit the dialog width.
    pub(in crate::services::server) fn raw_line(mut self, text: impl Into<String>) -> Self {
        self.body.push(Body::RawLine(text.into()));
        self
    }

    pub(in crate::services::server) fn child(mut self, node: Node<M>) -> Self {
        self.body.push(Body::Child(Box::new(node)));
        self
    }

    /// A choice in the body, for a class browser or other drill-down view.
    pub(in crate::services::server) fn choice(mut self, label: impl Into<String>, msg: M) -> Self {
        self.body.push(Body::Choice(label.into(), msg));
        self
    }

    pub(in crate::services::server) fn button(mut self, label: &str, msg: M) -> Self {
        self.footer.push((label.to_owned(), msg));
        self
    }

    pub(in crate::services::server) fn pagination(
        mut self,
        page: usize,
        pages: usize,
        msg: impl Fn(usize) -> M,
    ) -> Self {
        let arrow = |label, target: Option<usize>| {
            match target {
                Some(page) => ui::clickable(label, control_style(), msg(page)),
                None => ui::text(label, BtnStyle::default().dark().grey()),
            }
            .w(ARROW_WIDTH)
            .h(CONTROL_HEIGHT)
            .flex_shrink(0)
        };
        self.pagination = Some(Pagination {
            label: format!("{} / {}", page + 1, pages),
            prev: arrow("<", page.checked_sub(1)),
            next: arrow(">", (page + 1 < pages).then_some(page + 1)),
        });
        self
    }

    pub(in crate::services::server) fn build(self) -> Node<M>
    where
        M: Clone,
    {
        let width = self.width.unwrap_or_else(|| {
            auto_width(
                &self.title,
                self.body.iter().filter_map(|body| match body {
                    Body::Text(text) | Body::RawLine(text) | Body::Choice(text, _) => {
                        Some(text.as_str())
                    }
                    Body::Child(_) => None,
                }),
            )
        });
        let inner = inner_width(width);
        let (page_label, prev, next) = match self.pagination {
            Some(pagination) => (
                Some(pagination.label),
                Some(pagination.prev),
                Some(pagination.next),
            ),
            None => (None, None, None),
        };
        let heading = build_heading(&self.title, inner, self.back, self.close, page_label);
        let mut panel = ui::background(BtnStyle::default().light())
            .w(width)
            .flex()
            .flex_col()
            .p(PAD)
            .with_child(heading);
        for body in self.body {
            panel = match body {
                Body::Text(text) => panel.with_child(
                    ui::col(
                        wrap(&text, text_capacity(inner))
                            .into_iter()
                            .map(|line| ui::text(line, text_style()).w(inner).h(LINE_HEIGHT)),
                    )
                    .mb(1),
                ),
                Body::RawLine(text) => {
                    panel.with_child(ui::text(text, text_style()).w(inner).h(LINE_HEIGHT))
                }
                Body::Choice(label, msg) => panel.with_child(
                    ui::col(wrap(&label, text_capacity(inner)).into_iter().map(|line| {
                        ui::clickable(line, control_style().align_left(), msg.clone())
                            .w(inner)
                            .h(LINE_HEIGHT)
                    }))
                    .mb(1),
                ),
                Body::Child(node) => panel.with_child(*node),
            };
        }
        if let Some(footer) = build_footer(self.footer, prev, next, inner) {
            panel = panel.with_child(footer);
        }
        ui::container()
            .always_on()
            .position_fixed()
            .inset(0)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .with_child(panel)
    }
}

fn build_heading<M>(
    title: &str,
    inner: u16,
    back: Option<M>,
    close: Option<M>,
    page_label: Option<String>,
) -> Node<M> {
    let mut reserved = 0_u16;
    if back.is_some() {
        reserved += BACK_WIDTH + 1;
    }
    if page_label.is_some() {
        reserved += PAGE_WIDTH + 1;
    }
    if close.is_some() {
        reserved += CLOSE_WIDTH + 1;
    }
    let title_width = inner.saturating_sub(reserved);
    let title_col = ui::col(
        wrap(title, usize::from(title_width / 2))
            .into_iter()
            .map(|line| {
                ui::text(line, BtnStyle::default().yellow().align_left())
                    .w(title_width)
                    .h(TITLE_HEIGHT)
            }),
    )
    .flex_grow(1);
    let mut bar = ui::row([]).w(inner).gap(1).mb(1);
    if let Some(msg) = back {
        bar = bar.with_child(
            ui::clickable("<", control_style(), msg)
                .w(BACK_WIDTH)
                .h(TITLE_HEIGHT)
                .flex_shrink(0),
        );
    }
    bar = bar.with_child(title_col);
    if let Some(label) = page_label {
        bar = bar.with_child(
            ui::text(label, BtnStyle::default().white().align_right())
                .w(PAGE_WIDTH)
                .h(TITLE_HEIGHT)
                .flex_shrink(0),
        );
    }
    if let Some(msg) = close {
        bar = bar.with_child(
            ui::clickable("Close", control_style(), msg)
                .w(CLOSE_WIDTH)
                .h(TITLE_HEIGHT)
                .flex_shrink(0),
        );
    }
    bar
}

fn build_footer<M>(
    mut buttons: Vec<(String, M)>,
    prev: Option<Node<M>>,
    next: Option<Node<M>>,
    width: u16,
) -> Option<Node<M>> {
    let primary = buttons.pop().map(|(label, msg)| {
        ui::clickable(label, primary_control_style(), msg)
            .h(CONTROL_HEIGHT)
            .flex_grow(1)
    });
    let mut left: Vec<Node<M>> = buttons
        .into_iter()
        .map(|(label, msg)| {
            let btn_width = u16::try_from(preferred_width(&label).saturating_add(4))
                .unwrap_or(24)
                .clamp(18, 36);
            ui::clickable(label, control_style(), msg)
                .w(btn_width)
                .h(CONTROL_HEIGHT)
                .flex_shrink(0)
        })
        .collect();
    left.extend(prev);
    left.extend(next);

    match (left.is_empty(), primary) {
        (true, None) => None,
        (true, Some(primary)) => Some(ui::row([primary]).w(width).mt(1)),
        (false, None) => Some(ui::row(left).w(width).gap(1).mt(1)),
        (false, Some(primary)) => Some(
            ui::row([ui::row(left).gap(1).flex_shrink(0), primary])
                .w(width)
                .gap(1)
                .mt(1),
        ),
    }
}
