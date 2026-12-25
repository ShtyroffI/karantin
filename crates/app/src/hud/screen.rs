//! A plain description of the panel: boxes and texts with their places, without AppKit.

use objc2_foundation::{NSPoint, NSPointInRect, NSRect, NSSize};
use sim::troops::TroopKind;

use super::HudButton;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxStyle {
    Strip,
    StripEdge,
    Plate,
    Button,
    /// A chosen tool or a switched on view.
    Chosen,
    /// The big button to start and the current speed.
    Green,
    Blue,
    Troops,
    TroopsOpen,
    /// The square with the colour of the troop.
    Mark(TroopKind),
    /// The colour of a house on the scale of heights.
    Shade([u8; 3]),
    BarTrack,
    Bar,
    /// The bar while it fills up again.
    BarReload,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextStyle {
    Body,
    Header,
    Price,
    Unaffordable,
    Money,
    /// Good news.
    Green,
    Warning,
    Victory,
    Defeat,
}

impl TextStyle {
    pub fn font_size(self) -> f64 {
        match self {
            Self::Money => 28.0,
            Self::Victory | Self::Defeat => 30.0,
            _ => 13.0,
        }
    }

    pub fn line_height(self) -> f64 {
        (self.font_size() * 1.23).round()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Box {
        frame: NSRect,
        style: BoxStyle,
        button: Option<HudButton>,
    },
    Text {
        frame: NSRect,
        text: String,
        style: TextStyle,
    },
}

/// Tells how wide a text is in its style.
pub type Measure<'a> = dyn Fn(&str, TextStyle) -> f64 + 'a;

/// Items from the lowest to the highest.
#[derive(Debug, Default)]
pub struct Screen {
    pub items: Vec<Item>,
}

impl Screen {
    pub fn add_box(&mut self, frame: NSRect, style: BoxStyle) {
        self.items.push(Item::Box {
            frame,
            style,
            button: None,
        });
    }

    pub fn add_button(&mut self, frame: NSRect, style: BoxStyle, button: HudButton) {
        self.items.push(Item::Box {
            frame,
            style,
            button: Some(button),
        });
    }

    /// Adds a text of one line. `place` gets its size and returns its top left corner.
    pub fn add_text(
        &mut self,
        text: impl Into<String>,
        style: TextStyle,
        measure: &Measure,
        place: impl FnOnce(NSSize) -> NSPoint,
    ) {
        let text = text.into();
        let size = NSSize::new(measure(&text, style), style.line_height());
        let frame = NSRect::new(place(size), size);
        self.items.push(Item::Text { frame, text, style });
    }

    pub fn button_at(&self, point: NSPoint) -> Option<HudButton> {
        self.items.iter().rev().find_map(|item| match item {
            Item::Box { frame, button, .. } if NSPointInRect(point, *frame) => *button,
            _ => None,
        })
    }

    pub fn covers(&self, point: NSPoint) -> bool {
        self.items
            .iter()
            .any(|item| matches!(item, Item::Box { frame, .. } if NSPointInRect(point, *frame)))
    }
}

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}
