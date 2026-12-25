//! The plates in the bottom corners of the map: the scale of heights and the card of a troop,
//! which also goes along with the cursor.

use objc2_foundation::{NSPoint, NSSize};

use super::screen::{BoxStyle, Measure, Screen, TextStyle, rect};
use super::{CardRow, CardState, HudButton, LegendState};

const MARGIN: f64 = 14.0;
const PADDING: f64 = 9.0;
const LINE_STEP: f64 = 17.0;
/// Between a name and its value.
const GAP: f64 = 16.0;

/// Wide enough for the usual numbers, so that the card keeps its size while they change.
const CARD_WIDTH: f64 = 218.0;
const MARK_SIZE: f64 = 9.0;
const NAME_AFTER_MARK: f64 = 14.0;
const BAR_HEIGHT: f64 = 4.0;
/// From the top of the bar to the first row.
const BAR_STEP: f64 = 9.0;
const REFILL_GAP: f64 = 5.0;
const REFILL_HEIGHT: f64 = 20.0;

const SHADE_WIDTH: f64 = 30.0;
const SHADE_HEIGHT: f64 = 10.0;
const SHADE_STEP: f64 = 13.0;

/// Where the card of a troop goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CardPlace {
    /// Beside this cursor.
    Cursor(NSPoint),
    /// In the right corner, this far above the bottom of the window.
    /// shortcut: with the shop open in a window lower than 435 points it covers the census; make
    /// the card shorter there if somebody plays in such a window.
    Corner { above_bottom: f64 },
}

pub fn card(state: &CardState, place: CardPlace, window: NSSize, measure: &Measure) -> Screen {
    let is_pinned = matches!(place, CardPlace::Corner { .. });
    // Nobody can reach a button that runs away from the cursor.
    let offered = (state.refill.as_ref().filter(|_| !is_pinned)).map(|price| CardRow {
        name: "Пополнить",
        value: price.text.clone(),
        is_bad: !price.is_affordable,
    });
    let rows: Vec<&CardRow> = state.rows.iter().chain(&offered).collect();
    let button = state.refill.as_ref().filter(|_| is_pinned);

    let size = NSSize::new(
        card_width(state, &rows, measure),
        2.0 * PADDING
            + LINE_STEP
            + BAR_STEP
            + rows.len() as f64 * LINE_STEP
            + button.map_or(0.0, |_| REFILL_GAP + REFILL_HEIGHT),
    );
    let corner = match place {
        CardPlace::Cursor(cursor) => super::layout::beside_cursor(cursor, size, window),
        CardPlace::Corner { above_bottom } => NSPoint::new(
            window.width - MARGIN - size.width,
            (window.height - above_bottom - MARGIN - size.height).max(0.0),
        ),
    };
    let (left, width) = (corner.x + PADDING, size.width - 2.0 * PADDING);
    let mut screen = Screen::default();
    screen.add_box(
        rect(corner.x, corner.y, size.width, size.height),
        BoxStyle::Plate,
    );

    let mut top = corner.y + PADDING;
    let mark_top = top + (TextStyle::Body.line_height() - MARK_SIZE) / 2.0;
    screen.add_box(
        rect(left, mark_top, MARK_SIZE, MARK_SIZE),
        BoxStyle::Mark(state.kind),
    );
    screen.add_text(state.title.as_str(), TextStyle::Body, measure, |_| {
        NSPoint::new(left + NAME_AFTER_MARK, top)
    });
    top += LINE_STEP;

    screen.add_box(rect(left, top, width, BAR_HEIGHT), BoxStyle::BarTrack);
    let filled = (width * f64::from(state.bar.part.clamp(0.0, 1.0))).round();
    if filled > 0.0 {
        let style = if state.bar.is_reloading {
            BoxStyle::BarReload
        } else {
            BoxStyle::Bar
        };
        screen.add_box(rect(left, top, filled, BAR_HEIGHT), style);
    }
    top += BAR_STEP;

    for row in rows {
        card_row(&mut screen, row, NSPoint::new(left, top), width, measure);
        top += LINE_STEP;
    }
    if let Some(price) = button {
        let frame = rect(left, top + REFILL_GAP, width, REFILL_HEIGHT);
        let text = format!("Пополнить, {}", price.text);
        let style = if price.is_affordable {
            TextStyle::Body
        } else {
            TextStyle::Unaffordable
        };
        screen.add_button(frame, BoxStyle::Green, HudButton::Refill);
        screen.add_text(text, style, measure, |size| {
            NSPoint::new(
                (frame.origin.x + (frame.size.width - size.width) / 2.0).round(),
                frame.origin.y + (frame.size.height - size.height) / 2.0,
            )
        });
    }
    screen
}

fn card_width(state: &CardState, rows: &[&CardRow], measure: &Measure) -> f64 {
    let text = |text: &str| measure(text, TextStyle::Body);
    let rows = rows
        .iter()
        .map(|row| text(row.name) + GAP + text(&row.value));
    let widest = rows.fold(NAME_AFTER_MARK + text(&state.title), f64::max);
    (widest + 2.0 * PADDING).max(CARD_WIDTH)
}

/// The name on the left and the value on the right.
fn card_row(screen: &mut Screen, row: &CardRow, place: NSPoint, width: f64, measure: &Measure) {
    screen.add_text(row.name, TextStyle::Header, measure, |_| place);
    let style = if row.is_bad {
        TextStyle::Warning
    } else {
        TextStyle::Body
    };
    screen.add_text(row.value.as_str(), style, measure, |size| {
        NSPoint::new(place.x + width - size.width, place.y)
    });
}

/// The scale of heights in the left corner, this far above the bottom of the window.
pub fn legend(state: &LegendState, above_bottom: f64, window: NSSize, measure: &Measure) -> Screen {
    const NAMES: [&str; 2] = ["Высота, м", "Дальность, +м"];
    let names = NAMES
        .map(|name| measure(name, TextStyle::Header))
        .into_iter()
        .fold(0.0, f64::max);
    let steps_left = MARGIN + PADDING + names + GAP / 2.0;
    let right = steps_left + state.steps.len() as f64 * SHADE_WIDTH;
    let height = 2.0 * PADDING + 3.0 * LINE_STEP + SHADE_STEP;
    let plate_top = window.height - above_bottom - MARGIN - height;
    let mut screen = Screen::default();
    screen.add_box(
        rect(MARGIN, plate_top, right + PADDING - MARGIN, height),
        BoxStyle::Plate,
    );

    let left = MARGIN + PADDING;
    let mut top = plate_top + PADDING;
    screen.add_text(
        "ВЫСОТА ДОМОВ",
        TextStyle::Header,
        measure,
        |_| NSPoint::new(left, top),
    );
    screen.add_text(state.tallest.as_str(), TextStyle::Body, measure, |size| {
        NSPoint::new(right - size.width, top)
    });
    top += LINE_STEP;
    for (index, step) in state.steps.iter().enumerate() {
        let shade_left = steps_left + index as f64 * SHADE_WIDTH;
        screen.add_box(
            rect(shade_left, top, SHADE_WIDTH, SHADE_HEIGHT),
            BoxStyle::Shade(step.color),
        );
        let lines = [
            (&step.metres, TextStyle::Body),
            (&step.bonus, TextStyle::Green),
        ];
        for (line, (text, style)) in lines.into_iter().enumerate() {
            let text_top = top + SHADE_STEP + line as f64 * LINE_STEP;
            screen.add_text(text.as_str(), style, measure, |size| {
                NSPoint::new(shade_left + (SHADE_WIDTH - size.width) / 2.0, text_top)
            });
        }
    }
    for (line, name) in NAMES.into_iter().enumerate() {
        let text_top = top + SHADE_STEP + line as f64 * LINE_STEP;
        screen.add_text(name, TextStyle::Header, measure, |_| {
            NSPoint::new(left, text_top)
        });
    }
    screen
}
