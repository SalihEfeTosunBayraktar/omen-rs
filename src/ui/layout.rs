use crate::config::LayoutTokens;
use crate::ui::actions::NavTab;
use crate::ui::geometry::RectF;
use crate::ui::icons;
use crate::ui::items::{Align, HitTarget, Item, Kind, Layout, TextStyle, Tone};
use crate::ui::state::UiState;
use crate::ui::{layout_main, layout_settings};

// Measures single-line text width in DIPs (DirectWrite in production, a stub in tests)
pub type Measure<'a> = &'a dyn Fn(&str, TextStyle) -> f32;

const CAPTION_ROW: f32 = 20.0;
const ICON_BUTTON: f32 = 28.0;

// Top-down flyout builder: a vertical cursor plus helpers that append draw/hit items
pub struct Builder<'a> {
    pub t: &'a LayoutTokens,
    pub measure: Measure<'a>,
    pub left: f32,
    pub width: f32,
    pub y: f32,
    pub items: Vec<Item>,
}

impl<'a> Builder<'a> {
    pub fn new(t: &'a LayoutTokens, measure: Measure<'a>) -> Self {
        let width = (t.flyout_width - t.padding * 2.0).max(120.0);
        Self { t, measure, left: t.padding, width, y: t.padding, items: Vec::new() }
    }

    // Reserves a full-width row of `height` and advances the cursor
    pub fn take(&mut self, height: f32) -> RectF {
        let rect = RectF::from_xywh(self.left, self.y, self.width, height);
        self.y += height;
        rect
    }

    pub fn gap(&mut self) {
        self.y += self.t.gap;
    }

    pub fn push(&mut self, rect: RectF, kind: Kind) {
        self.items.push(Item { rect, kind, target: None, enabled: true });
    }

    pub fn push_hit(&mut self, rect: RectF, kind: Kind, target: HitTarget, enabled: bool) {
        self.items.push(Item { rect, kind, target: Some(target), enabled });
    }

    pub fn text(&mut self, rect: RectF, text: &str, style: TextStyle, tone: Tone, align: Align) {
        let kind = Kind::Text { text: text.to_string(), style, tone, align };
        self.push(rect, kind);
    }

    pub fn caption(&mut self, text: &str) -> RectF {
        let rect = self.take(CAPTION_ROW);
        self.text(rect, text, TextStyle::Caption, Tone::Muted, Align::Left);
        rect
    }

    // Square icon button whose right edge sits at `right`
    pub fn icon_button(&mut self, right: f32, row: RectF, glyph: &'static str, target: HitTarget) -> RectF {
        let rect = RectF::from_xywh(right - ICON_BUTTON, row.center_y() - ICON_BUTTON * 0.5, ICON_BUTTON, ICON_BUTTON);
        let kind = Kind::IconButton { glyph, active: false, tone: Tone::Primary };
        self.push_hit(rect, kind, target, true);
        rect
    }

    // Equal-width segmented control; `target` maps the segment index to its hit target
    pub fn segmented(&mut self, labels: &[&str], selected: usize, target: fn(u8) -> HitTarget, enabled: bool) {
        let track = self.take(self.t.segment_height);
        self.push(track, Kind::Track);
        let inner = track.inset(2.0, 2.0);
        let seg_w = inner.width() / labels.len().max(1) as f32;
        for (idx, label) in labels.iter().enumerate() {
            let rect = RectF::from_xywh(inner.left + seg_w * idx as f32, inner.top, seg_w, inner.height());
            let kind = Kind::Segment { text: (*label).to_string(), selected: idx == selected };
            self.push_hit(rect, kind, target(idx as u8), enabled);
        }
    }

    // A binary preference: label on the left, a single toggle on the right
    pub fn toggle_row(&mut self, label: &str, on: bool, target: HitTarget, enabled: bool) {
        let row = self.take(self.t.row_height);
        let toggle = self.toggle_rect(row.right, row);
        self.text(RectF::from_xywh(row.left, row.top, toggle.left - row.left - 8.0, row.height()), label, TextStyle::Body, Tone::Primary, Align::Left);
        self.push_hit(toggle, Kind::Toggle { on }, target, enabled);
    }

    pub fn toggle_rect(&self, right: f32, row: RectF) -> RectF {
        let (w, h) = (self.t.toggle_width, self.t.toggle_height);
        RectF::from_xywh(right - w, row.center_y() - h * 0.5, w, h)
    }

    pub fn finish(self) -> Layout {
        Layout { width: self.t.flyout_width, height: self.y + self.t.padding, items: self.items }
    }
}

// Builds the complete frame for the active view from UI state and theme tokens
pub fn compute_layout(state: &UiState, measure: Measure<'_>) -> Layout {
    let mut b = Builder::new(&state.bundle.theme.layout, measure);
    match state.active_tab {
        NavTab::Main => layout_main::build(&mut b, state),
        NavTab::Settings => layout_settings::build(&mut b, state),
    }
    b.finish()
}

// Header shared by both views: logo + title, or back + title, with icon actions on the right
pub fn build_header(b: &mut Builder<'_>, state: &UiState) {
    let row = b.take(b.t.header_height);
    let right = row.right;
    let title_left = match state.active_tab {
        NavTab::Main => {
            let s = b.t.logo_size;
            b.push(RectF::from_xywh(row.left, row.center_y() - s * 0.5, s, s), Kind::Logo);
            let settings = b.icon_button(right, row, icons::SETTINGS, HitTarget::OpenSettings);
            let glyph = if state.is_dark() { icons::SUN } else { icons::MOON };
            b.icon_button(settings.left - 4.0, row, glyph, HitTarget::ThemeToggle);
            row.left + s + 10.0
        }
        NavTab::Settings => {
            let back = b.icon_button(row.left + ICON_BUTTON, row, icons::BACK, HitTarget::Back);
            b.icon_button(right, row, icons::POWER, HitTarget::Exit);
            back.right + 6.0
        }
    };
    let title = match state.active_tab {
        NavTab::Main => state.bundle.app.app.name.clone(),
        NavTab::Settings => state.text("settings.title").to_string(),
    };
    let rect = RectF::from_xywh(title_left, row.top, (right - 64.0 - title_left).max(40.0), row.height());
    b.text(rect, &title, TextStyle::Title, Tone::Primary, Align::Left);
}
