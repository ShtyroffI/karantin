//! Turns a screen into AppKit views.

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::*;
use objc2_foundation::{NSRect, NSSize, NSString};
use sim::troops::TroopKind;

use super::Drawing;
use super::screen::{BoxStyle, Item, Screen, TextStyle};

const BUTTON_FILL: Rgb = (38, 41, 52);
const BUTTON_BORDER: Rgb = (77, 81, 94);
const GREEN_FILL: Rgb = (61, 122, 80);
const GREEN_BORDER: Rgb = (111, 227, 148);
const BLUE_BORDER: Rgb = (90, 162, 255);
const BRIGHT: Rgb = (235, 240, 255);
const PLATE_OPACITY: f64 = 0.86;

type Rgb = (u8, u8, u8);

pub struct Painter {
    window_view: Retained<NSView>,
    thread: MainThreadMarker,
}

impl Painter {
    pub fn new(window_view: &NSView, thread: MainThreadMarker) -> Self {
        Self {
            window_view: window_view.retain(),
            thread,
        }
    }

    pub fn window_size(&self) -> NSSize {
        self.window_view.bounds().size
    }

    pub fn text_width(&self, text: &str, style: TextStyle) -> f64 {
        let label = self.label(text, style);
        label.sizeToFit();
        label.frame().size.width.ceil()
    }

    /// Removes the old views of a drawing and adds the views of the new screen under this view,
    /// or on top.
    pub fn replace(&self, drawing: &mut Drawing, screen: Screen, above: Option<&NSView>) {
        for view in drawing.views.drain(..) {
            view.removeFromSuperview();
        }
        drawing.views = screen.items.iter().map(|item| self.view(item)).collect();
        for view in &drawing.views {
            match above {
                Some(above) => self.window_view.addSubview_positioned_relativeTo(
                    view,
                    NSWindowOrderingMode::Below,
                    Some(above),
                ),
                None => self.window_view.addSubview(view),
            }
        }
        drawing.screen = screen;
    }

    fn view(&self, item: &Item) -> Retained<NSView> {
        match item {
            Item::Box { frame, style, .. } => self.plain_box(*frame, *style).into_super(),
            Item::Text { frame, text, style } => {
                let label = self.label(text, *style);
                label.setFrame(*frame);
                label.into_super().into_super()
            }
        }
    }

    fn plain_box(&self, frame: NSRect, style: BoxStyle) -> Retained<NSBox> {
        let view = NSBox::initWithFrame(NSBox::alloc(self.thread), frame);
        view.setBoxType(NSBoxType::Custom);
        view.setTitlePosition(NSTitlePosition::NoTitle);
        let (fill, border) = box_colors(style);
        view.setFillColor(&fill);
        match border {
            Some(border) => {
                view.setBorderWidth(1.0);
                view.setBorderColor(&border);
            }
            None => view.setBorderWidth(0.0),
        }
        view.setCornerRadius(0.0);
        view
    }

    fn label(&self, text: &str, style: TextStyle) -> Retained<NSTextField> {
        let label = NSTextField::labelWithString(&NSString::from_str(text), self.thread);
        label.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
            style.font_size(),
            font_weight(style),
        )));
        label.setTextColor(Some(&text_color(style)));
        label
    }
}

fn font_weight(style: TextStyle) -> f64 {
    // SAFETY: the constants are provided by AppKit and never change.
    unsafe {
        match style {
            TextStyle::Money | TextStyle::Victory | TextStyle::Defeat => NSFontWeightBold,
            TextStyle::Price | TextStyle::Unaffordable => NSFontWeightMedium,
            _ => NSFontWeightRegular,
        }
    }
}

/// The fill and the border of a box.
fn box_colors(style: BoxStyle) -> (Retained<NSColor>, Option<Retained<NSColor>>) {
    let bordered = |fill, border| (color(fill), Some(color(border)));
    let flat = |fill| (color(fill), None);
    match style {
        BoxStyle::Strip => flat((22, 25, 33)),
        BoxStyle::StripEdge => flat((70, 128, 111)),
        BoxStyle::Plate => (translucent((12, 13, 16), PLATE_OPACITY), None),
        BoxStyle::Button => bordered(BUTTON_FILL, BUTTON_BORDER),
        BoxStyle::Chosen => bordered((64, 71, 92), BRIGHT),
        BoxStyle::Green => bordered(GREEN_FILL, GREEN_BORDER),
        BoxStyle::Blue => bordered((29, 55, 104), (76, 127, 208)),
        BoxStyle::Troops => bordered(BUTTON_FILL, BLUE_BORDER),
        BoxStyle::TroopsOpen => bordered((52, 82, 134), BRIGHT),
        BoxStyle::Mark(kind) => flat(troop_color(kind)),
        BoxStyle::Shade([red, green, blue]) => flat((red, green, blue)),
        BoxStyle::BarTrack => flat((52, 56, 68)),
        BoxStyle::Bar => flat((255, 217, 112)),
        BoxStyle::BarReload => flat((120, 170, 255)),
    }
}

fn troop_color(kind: TroopKind) -> Rgb {
    match kind {
        TroopKind::Garrison => (214, 52, 140),
        TroopKind::Mortar => (205, 150, 235),
        TroopKind::Sniper => (240, 200, 70),
        TroopKind::Turret => (80, 140, 255),
        TroopKind::Depot => (255, 140, 40),
    }
}

fn text_color(style: TextStyle) -> Retained<NSColor> {
    color(match style {
        TextStyle::Body => (223, 227, 232),
        TextStyle::Header => (139, 144, 153),
        TextStyle::Price | TextStyle::Money => (255, 217, 112),
        TextStyle::Unaffordable | TextStyle::Warning | TextStyle::Defeat => (240, 115, 107),
        TextStyle::Green | TextStyle::Victory => (141, 240, 155),
    })
}

fn color(rgb: Rgb) -> Retained<NSColor> {
    translucent(rgb, 1.0)
}

fn translucent((red, green, blue): Rgb, opacity: f64) -> Retained<NSColor> {
    let part = |value: u8| f64::from(value) / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(part(red), part(green), part(blue), opacity)
}
