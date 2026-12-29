//! Configured welcome message using the same shell as Zinc's other dialogs.

use insim::identifiers::ConnectionId;
use insim_extra::ui::Node;

use super::{
    ui::dialog::{Dialog, auto_width, inner_width, paginate, text_capacity, wrap},
    zinc::{Msg, Panel},
};
use lfsplanet_zinc::settings::MotdSettings;

const LINES_PER_PAGE: usize = 20;

#[derive(Debug)]
pub(crate) struct Motd {
    title: String,
    lines: Vec<String>,
    width: u16,
}

impl Motd {
    pub(crate) fn new(settings: &MotdSettings) -> Self {
        let width = auto_width(&settings.title, &settings.lines);
        Self {
            title: settings.title.clone(),
            lines: settings
                .lines
                .iter()
                .flat_map(|line| wrap(line, text_capacity(inner_width(width))))
                .collect(),
            width,
        }
    }

    pub(crate) fn render(&self, ucid: ConnectionId, page: usize) -> Node<Msg> {
        let (page, pages) = paginate(self.lines.len(), LINES_PER_PAGE, page);
        let mut dialog = Dialog::new(&self.title).width(self.width);
        for line in self
            .lines
            .iter()
            .skip(page * LINES_PER_PAGE)
            .take(LINES_PER_PAGE)
        {
            dialog = dialog.raw_line(line);
        }
        if pages > 1 {
            dialog = dialog.pagination(page, pages, |page| Msg::WelcomePage(ucid, page));
        }
        dialog.close(Msg::Close(Panel::Welcome, ucid)).build()
    }
}
