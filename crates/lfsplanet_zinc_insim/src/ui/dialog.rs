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
const CLOSE_WIDTH: u16 = 14;
const ARROW_WIDTH: u16 = 8;
const FOOTER_BUTTON_WIDTH: u16 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Align {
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

pub(crate) fn inner_width(width: u16) -> u16 {
    width.saturating_sub(2 * PAD)
}

pub(crate) fn auto_width(title: &str, lines: impl IntoIterator<Item = impl AsRef<str>>) -> u16 {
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
pub(crate) fn paginate(total: usize, per_page: usize, page: usize) -> (usize, usize) {
    let pages = total.div_ceil(per_page).max(1);
    (page.min(pages - 1), pages)
}

// Leave horizontal room for text at common widescreen ratios.
// LFS otherwise compresses long button labels to fit, making dense tables tiny.
pub(crate) fn text_capacity(width: u16) -> usize {
    usize::from(width) * 4 / 5
}

fn preferred_width(text: &str) -> usize {
    visible_len(text).saturating_mul(5).div_ceil(4)
}

pub(crate) fn text_style() -> BtnStyle {
    BtnStyle::default().white().align_left()
}

fn table_header_style() -> BtnStyle {
    BtnStyle::default().yellow()
}

fn control_style() -> BtnStyle {
    BtnStyle::default().dark().white()
}

/// Wrap by visible characters, keeping LFS colour codes attached and carrying
/// the current colour onto subsequent buttons. Split oversized words too.
pub(crate) fn wrap(text: &str, capacity: usize) -> Vec<String> {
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
pub(crate) fn table_header<M>(cells: &[(u16, Align, &str)]) -> Node<M> {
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
                .flex_none(),
        );
    }
    row
}

/// Compact zebra-striped table row: odd rows paint a full-width dark band,
/// even rows stay transparent over the light dialog panel.
pub(crate) fn table_row<M>(row_index: usize, cells: &[(u16, Align, &str)]) -> Node<M> {
    let styled: Vec<_> = cells
        .iter()
        .map(|&(width, align, text)| (width, align, text, BtnStyle::default().white()))
        .collect();
    table_row_styled(row_index, &styled)
}

/// Zebra-striped table row with per-cell text colours (e.g. muted label + bright value).
pub(crate) fn table_row_styled<M>(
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
                .map(|line| ui::text(line, styled).w_full().h(LINE_HEIGHT)),
        )
        .w(width)
        .flex_none();
        row = row.with_child(cell);
    }
    row
}

/// Width may be chosen for a table, or inferred from text and bounded for
/// readability. Height follows the content. The completed panel is centred.
pub(crate) struct Dialog<M> {
    title: String,
    width: Option<u16>,
    close: Option<M>,
    badge: Option<(String, BtnStyle)>,
    backdrop: bool,
    body: Vec<Body<M>>,
    pagination: Option<Pagination<M>>,
    footer_buttons: Vec<Node<M>>,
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
    pub(crate) fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            width: None,
            close: None,
            badge: None,
            backdrop: false,
            body: Vec::new(),
            pagination: None,
            footer_buttons: Vec::new(),
        }
    }

    pub(crate) fn close(mut self, msg: M) -> Self {
        self.close = Some(msg);
        self
    }

    /// Right-aligned status label in the title bar (e.g. a countdown).
    pub(crate) fn badge(mut self, label: impl Into<String>, style: BtnStyle) -> Self {
        self.badge = Some((label.into(), style));
        self
    }

    /// Paint a full-viewport dark backdrop behind the dialog.
    pub(crate) fn backdrop(mut self) -> Self {
        self.backdrop = true;
        self
    }

    pub(crate) fn width(mut self, width: u16) -> Self {
        self.width = Some(width.clamp(48, 184));
        self
    }

    pub(crate) fn line(mut self, text: impl Into<String>) -> Self {
        self.body.push(Body::Text(text.into()));
        self
    }

    /// Append a line that has already been wrapped to fit the dialog width.
    pub(crate) fn raw_line(mut self, text: impl Into<String>) -> Self {
        self.body.push(Body::RawLine(text.into()));
        self
    }

    pub(crate) fn child(mut self, node: Node<M>) -> Self {
        self.body.push(Body::Child(Box::new(node)));
        self
    }

    /// A choice in the body, for a command list or menu.
    pub(crate) fn choice(mut self, label: impl Into<String>, msg: M) -> Self {
        self.body.push(Body::Choice(label.into(), msg));
        self
    }

    pub(crate) fn pagination(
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
            .flex_none()
        };
        self.pagination = Some(Pagination {
            label: format!("{} / {}", page + 1, pages),
            prev: arrow("<", page.checked_sub(1)),
            next: arrow(">", (page + 1 < pages).then_some(page + 1)),
        });
        self
    }

    /// Add a compact shortcut button to the footer row (greyed out when `msg` is `None`).
    pub(crate) fn footer_button(mut self, label: &str, msg: Option<M>) -> Self {
        let button = match msg {
            Some(msg) => ui::clickable(label, control_style(), msg),
            None => ui::text(label, BtnStyle::default().dark().grey()),
        }
        .w(FOOTER_BUTTON_WIDTH)
        .h(CONTROL_HEIGHT)
        .flex_none();
        self.footer_buttons.push(button);
        self
    }

    pub(crate) fn build(self) -> Node<M>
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
                Some((pagination.label, BtnStyle::default().white().align_right())),
                Some(pagination.prev),
                Some(pagination.next),
            ),
            None => (self.badge, None, None),
        };
        let heading = build_heading(&self.title, inner, self.close, page_label);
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
                            .map(|line| ui::text(line, text_style()).w_full().h(LINE_HEIGHT)),
                    )
                    .w_full()
                    .mb(1),
                ),
                Body::RawLine(text) => {
                    panel.with_child(ui::text(text, text_style()).w_full().h(LINE_HEIGHT))
                }
                Body::Choice(label, msg) => panel.with_child(
                    ui::col(wrap(&label, text_capacity(inner)).into_iter().map(|line| {
                        ui::clickable(line, control_style().align_left(), msg.clone())
                            .w_full()
                            .h(LINE_HEIGHT)
                    }))
                    .w_full()
                    .mb(1),
                ),
                Body::Child(node) => panel.with_child(*node),
            };
        }
        if let Some(footer) = build_footer(prev, next, self.footer_buttons) {
            panel = panel.with_child(footer);
        }
        let outer = if self.backdrop {
            ui::background(BtnStyle::default().dark())
        } else {
            ui::container()
        };
        outer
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
    close: Option<M>,
    badge: Option<(String, BtnStyle)>,
) -> Node<M> {
    let mut reserved = 0_u16;
    if badge.is_some() {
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
                    .w_full()
                    .h(TITLE_HEIGHT)
            }),
    )
    .flex_1();
    let mut bar = ui::row([title_col]).w_full().gap(1).mb(1);
    if let Some((label, style)) = badge {
        bar = bar.with_child(
            ui::text(label, style)
                .w(PAGE_WIDTH)
                .h(TITLE_HEIGHT)
                .flex_none(),
        );
    }
    if let Some(msg) = close {
        bar = bar.with_child(
            ui::clickable("Close", control_style(), msg)
                .w(CLOSE_WIDTH)
                .h(TITLE_HEIGHT)
                .flex_none(),
        );
    }
    bar
}

fn build_footer<M>(
    prev: Option<Node<M>>,
    next: Option<Node<M>>,
    buttons: Vec<Node<M>>,
) -> Option<Node<M>> {
    let has_nav = prev.is_some() || next.is_some();
    let mut buttons = buttons.into_iter();
    let first_button = buttons
        .next()
        .map(|button| if has_nav { button.ml_auto() } else { button });
    let items: Vec<Node<M>> = prev
        .into_iter()
        .chain(next)
        .chain(first_button)
        .chain(buttons)
        .collect();
    (!items.is_empty()).then(|| ui::row(items).w_full().gap(1).mt(1))
}

#[cfg(test)]
mod tests {
    use insim::identifiers::ConnectionId;
    use insim_extra::ui::Canvas;

    use super::*;

    #[test]
    fn dialog_layout_stretches_body_and_splits_footer_controls() {
        let dialog = Dialog::new("Leaderboard")
            .width(96)
            .line("Body line")
            .raw_line("Raw line")
            .choice("Choice", 0_usize)
            .child(table_header(&[
                (14, Align::Center, "Pos"),
                (80, Align::Left, "Driver"),
            ]))
            .child(table_row(
                0,
                &[(14, Align::Center, "1"), (80, Align::Left, "Alice")],
            ))
            .pagination(1, 3, |p| p)
            .footer_button("Top", Some(0))
            .footer_button("Me", Some(2))
            .close(99)
            .build();

        let diff = Canvas::new(ConnectionId(1))
            .reconcile(dialog)
            .expect("layout reconciles");
        let rect = |text: &str| {
            let btn = diff
                .update
                .iter()
                .find(|btn| btn.text == text)
                .unwrap_or_else(|| panic!("missing button {text:?}"));
            (btn.l, btn.t, btn.w, btn.h)
        };

        let inner = u8::try_from(inner_width(96)).unwrap();
        let (title_l, _, title_w, _) = rect("Leaderboard");
        let (page_l, _, page_w, _) = rect("2 / 3");
        let (close_l, _, close_w, _) = rect("Close");
        let inner_right = title_l + inner;

        assert_eq!(title_w, inner - page_w - close_w - 2);
        assert_eq!(page_l, title_l + title_w + 1);
        assert_eq!(close_l + close_w, inner_right);

        assert_eq!(rect("Body line").2, inner);
        assert_eq!(rect("Raw line").2, inner);
        assert_eq!(rect("Choice").2, inner);
        assert_eq!(rect("Pos").2, 14);
        assert_eq!(rect("Driver").2, 80);
        assert_eq!(rect("1").2, 14);
        assert_eq!(rect("Alice").2, 80);

        let (prev_l, _, prev_w, _) = rect("<");
        let (next_l, _, _, _) = rect(">");
        let (top_l, _, top_w, _) = rect("Top");
        let (me_l, _, me_w, _) = rect("Me");

        assert_eq!(prev_l, title_l);
        assert_eq!(next_l, prev_l + prev_w + 1);
        assert_eq!(me_l + me_w, inner_right);
        assert_eq!(top_l + top_w + 1, me_l);
    }
}
