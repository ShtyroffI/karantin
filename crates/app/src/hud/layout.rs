//! Places everything on the screen for a state of the game.

use objc2_foundation::{NSPoint, NSRect, NSSize};

use super::screen::{BoxStyle, Measure, Screen, TextStyle, rect};
use super::strip;
use super::{BattleState, HudButton, HudState, PreparationState, ResultState};
use crate::world_clock::Speed;

const MARGIN: f64 = 14.0;
const TOP_PLATE_TOP: f64 = 6.0;
/// Under the information button of the window.
const BATTLE_PLATE_TOP: f64 = 56.0;
const PLATE_PADDING: NSSize = NSSize::new(7.0, 3.0);
const LINE_STEP: f64 = 18.0;

/// The buttons of the battle at the bottom right.
const SPEED_WIDTH: f64 = 60.0;
const SPEED_HEIGHT: f64 = 16.0;
const SPEED_STEP: f64 = 19.0;
const CONTROLS_HEIGHT: f64 = 3.0 * SPEED_STEP + SPEED_HEIGHT;
const RESTART_WIDTH: f64 = 135.0;
const RESTART_GAP: f64 = 7.0;

const RESULT_SMALLEST_WIDTH: f64 = 300.0;
const RESULT_PADDING: f64 = 22.0;
const RESULT_GAP: f64 = 12.0;
const RESULT_BUTTON: NSSize = NSSize::new(200.0, 40.0);

/// The tip stays this far from the cursor.
const TIP_OFFSET: f64 = 16.0;

pub fn screen(state: &HudState, window: NSSize, measure: &Measure) -> Screen {
    let mut screen = Screen::default();
    match state {
        HudState::Preparation(preparation) => {
            show_preparation(&mut screen, preparation, window, measure);
        }
        HudState::Battle(battle) => show_battle(&mut screen, battle, window, measure),
        HudState::Result(result) => show_result(&mut screen, result, window, measure),
    }
    screen
}

/// How much of the bottom of the window is taken in its left and in its right corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bottom {
    pub left: f64,
    pub right: f64,
}

pub fn bottom(state: &HudState, window: NSSize) -> Bottom {
    let strip = strip::height(window);
    match state {
        HudState::Preparation(_) => Bottom {
            left: strip,
            right: strip,
        },
        HudState::Battle(battle) => {
            let shop = battle.shop.as_ref().map_or(0.0, |_| strip);
            Bottom {
                left: shop,
                right: shop.max(MARGIN + CONTROLS_HEIGHT),
            }
        }
        HudState::Result(_) => Bottom::default(),
    }
}

/// The top left corner of a plate of this size. It goes to the other side of the cursor at the
/// edge of the window.
pub fn beside_cursor(cursor: NSPoint, size: NSSize, window: NSSize) -> NSPoint {
    let beside = |cursor: f64, length: f64, limit: f64| {
        let after = cursor + TIP_OFFSET;
        if after + length <= limit {
            after
        } else {
            (cursor - TIP_OFFSET - length).max(0.0)
        }
    };
    NSPoint::new(
        beside(cursor.x, size.width, window.width).round(),
        beside(cursor.y, size.height, window.height).round(),
    )
}

pub fn tip(point: NSPoint, text: &str, window: NSSize, measure: &Measure) -> Screen {
    let width = measure(text, TextStyle::Body) + 2.0 * PLATE_PADDING.width;
    let height = TextStyle::Body.line_height() + 2.0 * PLATE_PADDING.height;
    let NSPoint { x: left, y: top } = beside_cursor(point, NSSize::new(width, height), window);
    let mut screen = Screen::default();
    screen.add_box(rect(left, top, width, height), BoxStyle::Plate);
    screen.add_text(text, TextStyle::Body, measure, |_| {
        NSPoint::new(left + PLATE_PADDING.width, top + PLATE_PADDING.height)
    });
    screen
}

fn show_preparation(
    screen: &mut Screen,
    state: &PreparationState,
    window: NSSize,
    measure: &Measure,
) {
    let coverage = format!(
        "МАКС. ПОКРЫТИЕ: {}% ИЗ {}%",
        state.coverage, state.largest_coverage
    );
    let safe = format!(
        "ЖИТЕЛИ В БЕЗОПАСНОСТИ: {}% - НАЖМИТЕ Пробел, ЧТОБЫ НАЧАТЬ",
        state.safe
    );
    let mut lines = vec![
        (state.wave.clone(), TextStyle::Body),
        (coverage, TextStyle::Body),
        (safe, TextStyle::Green),
    ];
    lines.extend(warning(&state.message));
    top_plate(screen, &lines, window, measure);
    strip::preparation(screen, state, window, measure);
}

fn warning(message: &Option<String>) -> Option<(String, TextStyle)> {
    message.clone().map(|text| (text, TextStyle::Warning))
}

fn show_battle(screen: &mut Screen, state: &BattleState, window: NSSize, measure: &Measure) {
    let pause = state
        .speed
        .is_none()
        .then(|| ("Пауза".to_string(), TextStyle::Body));
    let lines: Vec<_> = std::iter::once((state.wave.clone(), TextStyle::Body))
        .chain(pause)
        .chain(warning(&state.message))
        .collect();
    top_plate(screen, &lines, window, measure);
    census_plate(screen, state, window, measure);
    if let Some(shop) = &state.shop {
        strip::troop_shop(screen, shop, window, measure);
    }
    battle_controls(screen, state, window, measure);
}

/// Lines in the middle of the top edge.
fn top_plate(
    screen: &mut Screen,
    lines: &[(String, TextStyle)],
    window: NSSize,
    measure: &Measure,
) {
    let size = plate_size(lines, measure);
    let left = ((window.width - size.width) / 2.0).round();
    screen.add_box(
        rect(left, TOP_PLATE_TOP, size.width, size.height),
        BoxStyle::Plate,
    );
    plate_lines(screen, lines, TOP_PLATE_TOP, measure, |width| {
        ((window.width - width) / 2.0).round()
    });
}

fn census_plate(screen: &mut Screen, state: &BattleState, window: NSSize, measure: &Measure) {
    let mut lines = vec![
        (
            format!("Осталось жителей {}%", state.remaining),
            TextStyle::Green,
        ),
        (format!("Зомби {}", state.zombies), TextStyle::Body),
    ];
    if state.out_of_ammunition > 0 {
        let silent = format!("Без патронов: {}", state.out_of_ammunition);
        lines.push((silent, TextStyle::Warning));
    }
    let size = plate_size(&lines, measure);
    let right = window.width - MARGIN;
    let frame = rect(
        right - size.width,
        BATTLE_PLATE_TOP,
        size.width,
        size.height,
    );
    screen.add_box(frame, BoxStyle::Plate);
    plate_lines(screen, &lines, BATTLE_PLATE_TOP, measure, |width| {
        right - PLATE_PADDING.width - width
    });
}

fn plate_size(lines: &[(String, TextStyle)], measure: &Measure) -> NSSize {
    let widest = lines
        .iter()
        .map(|(text, style)| measure(text, *style))
        .fold(0.0, f64::max);
    NSSize::new(
        widest + 2.0 * PLATE_PADDING.width,
        lines.len() as f64 * LINE_STEP + 2.0 * PLATE_PADDING.height,
    )
}

/// `left_of` tells where a line of this width starts.
fn plate_lines(
    screen: &mut Screen,
    lines: &[(String, TextStyle)],
    top: f64,
    measure: &Measure,
    left_of: impl Fn(f64) -> f64,
) {
    for (index, (text, style)) in lines.iter().enumerate() {
        let line_top = top + PLATE_PADDING.height + index as f64 * LINE_STEP;
        screen.add_text(text.as_str(), *style, measure, |size| {
            NSPoint::new(left_of(size.width), line_top + 1.0)
        });
    }
}

fn battle_controls(screen: &mut Screen, state: &BattleState, window: NSSize, measure: &Measure) {
    let left = window.width - MARGIN - SPEED_WIDTH;
    let top = window.height - MARGIN - CONTROLS_HEIGHT;
    let row = |index: usize| {
        rect(
            left,
            top + index as f64 * SPEED_STEP,
            SPEED_WIDTH,
            SPEED_HEIGHT,
        )
    };

    let restart = rect(
        left - RESTART_GAP - RESTART_WIDTH,
        top,
        RESTART_WIDTH,
        CONTROLS_HEIGHT,
    );
    centred_button(
        screen,
        restart,
        BoxStyle::Blue,
        HudButton::Restart,
        "Заново",
        measure,
    );
    let speeds = [Speed::Normal, Speed::Double, Speed::Quadruple];
    for (index, speed) in speeds.into_iter().enumerate() {
        let style = if state.speed == Some(speed) {
            BoxStyle::Green
        } else {
            BoxStyle::Button
        };
        let text = format!("{}x", speed.factor());
        let button = HudButton::Speed(speed);
        centred_button(screen, row(index), style, button, &text, measure);
    }
    let style = if state.shop.is_some() {
        BoxStyle::TroopsOpen
    } else {
        BoxStyle::Troops
    };
    let button = HudButton::OpenTroops;
    centred_button(screen, row(speeds.len()), style, button, "Войска", measure);
}

fn centred_button(
    screen: &mut Screen,
    frame: NSRect,
    style: BoxStyle,
    button: HudButton,
    text: &str,
    measure: &Measure,
) {
    screen.add_button(frame, style, button);
    screen.add_text(text, TextStyle::Body, measure, |size| {
        NSPoint::new(
            (frame.origin.x + (frame.size.width - size.width) / 2.0).round(),
            frame.origin.y + (frame.size.height - size.height) / 2.0,
        )
    });
}

fn show_result(screen: &mut Screen, state: &ResultState, window: NSSize, measure: &Measure) {
    let (title, title_style) = if state.is_victory {
        ("ПОБЕДА", TextStyle::Victory)
    } else {
        ("ПОРАЖЕНИЕ", TextStyle::Defeat)
    };
    let lines = state.lines.iter();
    let widest = lines
        .map(|line| measure(line, TextStyle::Body))
        .fold(measure(title, title_style), f64::max);
    let width = (widest + 2.0 * RESULT_PADDING).max(RESULT_SMALLEST_WIDTH);
    let lines_down = RESULT_PADDING + title_style.line_height() + RESULT_GAP;
    let buttons_down = lines_down + state.lines.len() as f64 * LINE_STEP + RESULT_GAP;
    let button_step = RESULT_BUTTON.height + RESULT_GAP;
    let buttons_height = state.buttons.len() as f64 * button_step - RESULT_GAP;
    let height = buttons_down + buttons_height + RESULT_PADDING;
    let top = ((window.height - height) / 2.0).round();
    let centred = |width: f64| ((window.width - width) / 2.0).round();

    screen.add_box(rect(centred(width), top, width, height), BoxStyle::Plate);
    screen.add_text(title, title_style, measure, |size| {
        NSPoint::new(centred(size.width), top + RESULT_PADDING)
    });
    for (index, line) in state.lines.iter().enumerate() {
        let line_top = top + lines_down + index as f64 * LINE_STEP;
        screen.add_text(line.as_str(), TextStyle::Body, measure, |size| {
            NSPoint::new(centred(size.width), line_top)
        });
    }
    for (index, &(button, text)) in state.buttons.iter().enumerate() {
        let frame = rect(
            centred(RESULT_BUTTON.width),
            top + buttons_down + index as f64 * button_step,
            RESULT_BUTTON.width,
            RESULT_BUTTON.height,
        );
        let style = match button {
            HudButton::Next => BoxStyle::Green,
            HudButton::NewGame => BoxStyle::Button,
            _ => BoxStyle::Blue,
        };
        centred_button(screen, frame, style, button, text, measure);
    }
}

#[cfg(test)]
mod tests;
