//! Zinc's shared dialog shell and table layout. Only the shell and actual
//! controls paint a background; labels stay transparent over the single panel.

use insim::insim::BtnStyle;
use insim_extra::ui::{self, Node};

const PAD: u16 = 4;
const LINE_HEIGHT: u16 = 5;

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

// Leave enough horizontal room for five-unit text at common widescreen ratios.
// LFS otherwise compresses long button labels to fit, making dense tables tiny.
pub(in crate::services::server) fn text_capacity(width: u16) -> usize {
    usize::from(width) * 2 / 3
}

fn preferred_width(text: &str) -> usize {
    visible_len(text).saturating_mul(3).div_ceil(2)
}

pub(in crate::services::server) fn text_style() -> BtnStyle {
    BtnStyle::default().white().align_left()
}

pub(in crate::services::server) fn secondary_style() -> BtnStyle {
    BtnStyle::default().light_grey().align_left()
}

fn control_style() -> BtnStyle {
    BtnStyle::default().light().black()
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

/// Transparent cells with consistent gutters. Each cell wraps independently;
/// the tallest cell determines the row height.
pub(in crate::services::server) fn table_row<M>(cells: &[(u16, &str)], style: BtnStyle) -> Node<M> {
    let mut height = LINE_HEIGHT;
    let mut row = ui::row([]);
    for &(width, text) in cells {
        let lines = wrap(text, text_capacity(width.saturating_sub(2)));
        let cell_height = u16::try_from(lines.len())
            .unwrap_or(u16::MAX)
            .saturating_mul(LINE_HEIGHT);
        height = height.max(cell_height);
        let cell = ui::col(lines.into_iter().map(|line| {
            ui::text(line, style)
                .w(width.saturating_sub(2))
                .h(LINE_HEIGHT)
        }))
        .w(width)
        .flex_shrink(0);
        row = row.with_child(cell);
    }
    row.h(height).mb(2)
}

/// Width may be chosen for a table, or inferred from text and bounded for
/// readability. Height follows the content. The completed panel is centred.
pub(in crate::services::server) struct Dialog<M> {
    title: String,
    width: Option<u16>,
    body: Vec<Body<M>>,
    footer: Vec<Node<M>>,
    navigation: Option<Node<M>>,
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
            body: Vec::new(),
            footer: Vec::new(),
            navigation: None,
        }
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
        self.footer
            .push(ui::clickable(label, control_style(), msg).h(7).flex_grow(1));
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
                None => ui::text(label, BtnStyle::default().grey()),
            }
            .w(14)
            .h(7)
        };
        self.navigation = Some(
            ui::row([
                arrow("<", page.checked_sub(1)),
                ui::text(
                    format!("{} / {}", page + 1, pages),
                    BtnStyle::default().light_grey(),
                )
                .w(24)
                .h(7),
                arrow(">", (page + 1 < pages).then_some(page + 1)),
            ])
            .gap(2)
            .justify_center()
            .mt(2),
        );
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
        let heading = ui::col(
            wrap(&self.title, usize::from(inner / 2))
                .into_iter()
                .map(|line| {
                    ui::text(line, BtnStyle::default().yellow().align_left())
                        .w(inner)
                        .h(7)
                }),
        )
        .mb(3);
        let mut panel = ui::background(BtnStyle::default().dark())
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
                    .mb(2),
                ),
                Body::RawLine(text) => {
                    panel.with_child(ui::text(text, text_style()).w(inner).h(LINE_HEIGHT).mb(2))
                }
                Body::Choice(label, msg) => panel.with_child(
                    ui::col(wrap(&label, text_capacity(inner)).into_iter().map(|line| {
                        ui::clickable(line, control_style().align_left(), msg.clone())
                            .w(inner)
                            .h(7)
                    }))
                    .mb(2),
                ),
                Body::Child(node) => panel.with_child(*node),
            };
        }
        if let Some(navigation) = self.navigation {
            panel = panel.with_child(navigation.w(inner));
        }
        if !self.footer.is_empty() {
            panel = panel.with_child(ui::row(self.footer).w(inner).gap(2).mt(3));
        }
        ui::container()
            .position_fixed()
            .inset(0)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .with_child(panel)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use insim::{
        Packet,
        identifiers::ConnectionId,
        insim::{Btn, BtnStyleFlags},
    };
    use insim_extra::ui::{Screen, id_pool::ClickIdPool};

    use super::*;

    fn drawn<M: Clone + Send + Sync + 'static>(node: Node<M>) -> Vec<Btn> {
        Screen::new(ConnectionId(2))
            .render(&mut ClickIdPool::new(), Instant::now(), |_| Some(node))
            .into_iter()
            .filter_map(|packet| match packet {
                Packet::Btn(btn) => Some(btn),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn wraps_words_unicode_and_colour_codes_without_losing_text() {
        assert_eq!(wrap("alpha beta gamma", 10), ["alpha beta", "gamma"]);
        assert_eq!(wrap("ééééé", 2), ["éé", "éé", "é"]);
        assert_eq!(wrap("^2abcdefgh", 4), ["^2abcd", "^2efgh"]);
        assert_eq!(
            wrap("^7alpha ^2beta gamma", 10),
            ["^7alpha ^2beta", "^2gamma"]
        );
        assert_eq!(wrap("a\n\nb", 10), ["a", "", "b"]);
    }

    #[test]
    fn shell_sizes_to_content_and_only_controls_have_extra_backgrounds() {
        let small = drawn(
            Dialog::new("Stats")
                .line("Loading...")
                .button("Close", ())
                .build(),
        );
        let large = drawn(Dialog::new("Welcome").line("A long welcome message with enough text to grow the dialog beyond the minimum width.").line("Another paragraph.").button("Close", ()).build());
        let background =
            |buttons: &[Btn]| buttons.iter().find(|b| b.text.is_empty()).unwrap().clone();
        let small_bg = background(&small);
        let large_bg = background(&large);
        assert!(large_bg.w > small_bg.w && large_bg.h > small_bg.h);
        for buttons in [&small, &large] {
            let panel = background(buttons);
            assert!((199..=201).contains(&(u16::from(panel.l) * 2 + u16::from(panel.w))));
            assert!((199..=201).contains(&(u16::from(panel.t) * 2 + u16::from(panel.h))));
            for btn in buttons {
                assert!(
                    btn.l >= panel.l
                        && u16::from(btn.l) + u16::from(btn.w)
                            <= u16::from(panel.l) + u16::from(panel.w)
                );
                assert!(
                    btn.t >= panel.t
                        && u16::from(btn.t) + u16::from(btn.h)
                            <= u16::from(panel.t) + u16::from(panel.h)
                );
                if !btn.text.is_empty() && btn.text != "Close" {
                    assert!(!btn.bstyle.flags.intersects(
                        BtnStyleFlags::DARK | BtnStyleFlags::LIGHT | BtnStyleFlags::CLICK
                    ));
                }
            }
        }
    }

    #[test]
    fn table_wraps_cells_without_overlapping_the_next_row() {
        let buttons = drawn(
            Dialog::new("Table")
                .width(80)
                .child(table_row(
                    &[
                        (24, "A vehicle with a long name that needs wrapping"),
                        (48, "Available"),
                    ],
                    text_style(),
                ))
                .child(table_row(
                    &[(24, "Next vehicle"), (48, "Locked")],
                    text_style(),
                ))
                .button("Close", ())
                .build(),
        );
        let at = |text| buttons.iter().find(|btn| btn.text == text).unwrap();
        assert_eq!(at("Available").l, at("Locked").l);
        assert_eq!(at("Available").t, at("A vehicle with").t);
        assert!(at("Next vehicle").t >= at("Available").t + 4 * u8::try_from(LINE_HEIGHT).unwrap());
    }
}
