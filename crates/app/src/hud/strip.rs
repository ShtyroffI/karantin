//! The strip across the bottom: troops, building, view, the start of the battle and money.

use game::Tool;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use sim::troops::TroopKind;

use super::screen::{BoxStyle, Measure, Screen, TextStyle, rect};
use super::{HudButton, PreparationState, Price, ShopState};

const PART_OF_WINDOW: f64 = 0.22;
/// Enough for the five rows of troops. The money stands to the right of them.
const SMALLEST_HEIGHT: f64 = 140.0;
const EDGE: f64 = 3.0;
const MARGIN: f64 = 14.0;
const COLUMN_GAP: f64 = 12.0;
const HEADER_TOP: f64 = 12.0;
const ROWS_TOP: f64 = 30.0;
const ROW_HEIGHT: f64 = 16.0;
const ROW_STEP: f64 = 19.0;
const READY_HEIGHT: f64 = 33.0;
/// A label adds 2 points of its own, so the text is seen about 7 points from the side.
const INSET: f64 = 4.0;
const MARK_SIZE: f64 = 9.0;
const MARK_LEFT: f64 = 26.0;
const NAME_AFTER_MARK_LEFT: f64 = 37.0;
/// The money is this far down the strip.
const MONEY_AT: f64 = 0.65;
/// In a low strip the money goes lower, to stay under this many rows. The other columns beside the
/// middle are no taller; only the troops are, and the money stands aside of them.
const ROWS_ABOVE_MONEY: f64 = 4.0;

/// Of the column with repairs where it stands on its own.
const REPAIR_WIDTH: f64 = 170.0;

/// Widths of the columns in a wide window and in the smallest one. In the smallest one the view
/// is wide enough for the repairs under it.
const WIDE_COLUMNS: [f64; 4] = [191.0, 158.0, 163.0, 171.0];
const NARROW_COLUMNS: [f64; 4] = [180.0, 130.0, 150.0, 110.0];

const TROOPS: [(TroopKind, &str, &str); 5] = [
    (TroopKind::Garrison, "[1]", "Гарнизон"),
    (TroopKind::Mortar, "[2]", "Миномёт"),
    (TroopKind::Sniper, "[3]", "Снайпер"),
    (TroopKind::Turret, "[4]", "Турель"),
    (TroopKind::Depot, "[5]", "Склад"),
];
const BUILDINGS: [(Tool, &str); 3] = [
    (Tool::Zone, "[B] Зона"),
    (Tool::Wall, "[Z] Стена"),
    (Tool::Gate, "[G] Ворота"),
];

#[derive(Clone, Copy)]
struct Column {
    left: f64,
    width: f64,
    top: f64,
}

impl Column {
    fn row(self, index: usize) -> NSRect {
        self.area(index as f64 * ROW_STEP, ROW_HEIGHT)
    }

    fn area(self, down: f64, height: f64) -> NSRect {
        rect(self.left, self.top + ROWS_TOP + down, self.width, height)
    }
}

pub fn height(window: NSSize) -> f64 {
    (window.height * PART_OF_WINDOW)
        .round()
        .max(SMALLEST_HEIGHT)
}

/// Troops and building stick to the left, view and battle to the right.
fn columns(window: NSSize) -> [Column; 4] {
    let around = 2.0 * MARGIN + 3.0 * COLUMN_GAP;
    let narrow: f64 = NARROW_COLUMNS.iter().sum();
    let wide: f64 = WIDE_COLUMNS.iter().sum();
    let stretch = ((window.width - around - narrow) / (wide - narrow)).clamp(0.0, 1.0);
    let [troops, building, view, battle] = std::array::from_fn(|index| {
        let narrow = NARROW_COLUMNS[index];
        (narrow + (WIDE_COLUMNS[index] - narrow) * stretch).floor()
    });
    let top = window.height - height(window);
    let column = |left, width| Column { left, width, top };
    let battle_left = window.width - MARGIN - battle;
    [
        column(MARGIN, troops),
        column(MARGIN + troops + COLUMN_GAP, building),
        column(battle_left - COLUMN_GAP - view, view),
        column(battle_left, battle),
    ]
}

/// The whole strip of the preparation.
pub fn preparation(
    screen: &mut Screen,
    state: &PreparationState,
    window: NSSize,
    measure: &Measure,
) {
    let shop = &state.shop;
    let [troops, building, view, battle] = columns(window);
    background(screen, window);
    troop_column(screen, troops, shop, true, measure);
    building_column(screen, building, shop, measure);
    view_column(screen, view, state, measure);
    let (repair, has_header) = repair_place(building, view);
    if has_header && (state.repair.is_some() || state.refill.is_some()) {
        header(screen, repair, "РЕМОНТ", measure);
    }
    repair_column(screen, repair, state, measure);
    battle_column(screen, battle, measure);
    money(screen, shop.money, window, measure);
}

/// The strip of the battle: only troops and money.
pub fn troop_shop(screen: &mut Screen, shop: &ShopState, window: NSSize, measure: &Measure) {
    let [troops, ..] = columns(window);
    background(screen, window);
    // In the battle the number keys change the speed.
    troop_column(screen, troops, shop, false, measure);
    money(screen, shop.money, window, measure);
}

fn background(screen: &mut Screen, window: NSSize) {
    let height = height(window);
    let top = window.height - height;
    screen.add_box(rect(0.0, top, window.width, height), BoxStyle::Strip);
    screen.add_box(rect(0.0, top, window.width, EDGE), BoxStyle::StripEdge);
}

fn header(screen: &mut Screen, column: Column, text: &str, measure: &Measure) {
    screen.add_text(text, TextStyle::Header, measure, |_| {
        NSPoint::new(column.left, column.top + HEADER_TOP)
    });
}

fn troop_column(
    screen: &mut Screen,
    column: Column,
    shop: &ShopState,
    shows_keys: bool,
    measure: &Measure,
) {
    header(screen, column, "ВЫЗОВ", measure);
    for (index, (kind, key, name)) in TROOPS.into_iter().enumerate() {
        let row = column.row(index);
        let tool = Tool::Troop(kind);
        tool_row(screen, row, shop, tool, measure);
        if shows_keys {
            label(screen, row, INSET, key, measure);
        }
        let mark_top = row.origin.y + (ROW_HEIGHT - MARK_SIZE) / 2.0;
        let mark = rect(row.origin.x + MARK_LEFT, mark_top, MARK_SIZE, MARK_SIZE);
        screen.add_box(mark, BoxStyle::Mark(kind));
        label(screen, row, NAME_AFTER_MARK_LEFT, name, measure);
    }
}

fn building_column(screen: &mut Screen, column: Column, shop: &ShopState, measure: &Measure) {
    header(screen, column, "СТРОЙКА", measure);
    for (index, (tool, name)) in BUILDINGS.into_iter().enumerate() {
        let row = column.row(index);
        tool_row(screen, row, shop, tool, measure);
        label(screen, row, INSET, name, measure);
    }
}

fn view_column(screen: &mut Screen, column: Column, state: &PreparationState, measure: &Measure) {
    header(screen, column, "ВИД", measure);
    let views = [
        (
            HudButton::ShowRanges,
            "[C] Дальность",
            state.are_ranges_shown,
        ),
        (
            HudButton::ShowHeights,
            "[H] Высота",
            state.are_heights_shown,
        ),
    ];
    for (index, (button, name, is_shown)) in views.into_iter().enumerate() {
        let row = column.row(index);
        screen.add_button(row, row_style(is_shown), button);
        label(screen, row, INSET, name, measure);
    }
}

/// Beside the building where there is room for one more column with its header, otherwise right
/// under the view, where a header would push the buttons into the money.
fn repair_place(building: Column, view: Column) -> (Column, bool) {
    let left = building.left + building.width + COLUMN_GAP;
    if left + REPAIR_WIDTH + COLUMN_GAP <= view.left {
        let column = Column {
            left,
            width: REPAIR_WIDTH,
            ..building
        };
        (column, true)
    } else {
        let column = Column {
            top: view.top + 2.0 * ROW_STEP,
            ..view
        };
        (column, false)
    }
}

/// Only what there is to do is listed.
fn repair_column(screen: &mut Screen, column: Column, state: &PreparationState, measure: &Measure) {
    let actions = [
        (HudButton::RepairAll, "Починить всё", &state.repair),
        (HudButton::RefillAll, "Пополнить всё", &state.refill),
    ];
    let offered = actions
        .into_iter()
        .filter_map(|(button, name, price)| Some((button, name, price.as_ref()?)));
    for (index, (button, name, price)) in offered.enumerate() {
        let row = column.row(index);
        screen.add_button(row, BoxStyle::Button, button);
        label(screen, row, INSET, name, measure);
        price_tag(screen, row, price, measure);
    }
}

fn battle_column(screen: &mut Screen, column: Column, measure: &Measure) {
    header(screen, column, "К БОЮ", measure);
    let ready = column.area(0.0, READY_HEIGHT);
    screen.add_button(ready, BoxStyle::Green, HudButton::Ready);
    label(screen, ready, INSET, "[Прб] ГОТОВ", measure);
    let sell = column.area(READY_HEIGHT + ROW_STEP - ROW_HEIGHT, ROW_HEIGHT);
    screen.add_button(sell, BoxStyle::Button, HudButton::SellAll);
    label(screen, sell, INSET, "ВЕРНУТЬ ВСЁ", measure);
}

fn row_style(is_chosen: bool) -> BoxStyle {
    if is_chosen {
        BoxStyle::Chosen
    } else {
        BoxStyle::Button
    }
}

/// The button of a tool with its price on the right.
fn tool_row(screen: &mut Screen, row: NSRect, shop: &ShopState, tool: Tool, measure: &Measure) {
    let style = row_style(shop.chosen == Some(tool));
    screen.add_button(row, style, HudButton::Tool(tool));
    let Some((_, price)) = shop.prices.0.iter().find(|(priced, _)| *priced == tool) else {
        return;
    };
    price_tag(screen, row, price, measure);
}

/// On the right of a button.
fn price_tag(screen: &mut Screen, row: NSRect, price: &Price, measure: &Measure) {
    let style = if price.is_affordable {
        TextStyle::Price
    } else {
        TextStyle::Unaffordable
    };
    screen.add_text(price.text.as_str(), style, measure, |size| {
        NSPoint::new(
            row.origin.x + row.size.width - INSET - size.width,
            middle(row, size),
        )
    });
}

/// A text inside a button, this far from its left side.
fn label(screen: &mut Screen, button: NSRect, left: f64, text: &str, measure: &Measure) {
    screen.add_text(text, TextStyle::Body, measure, |size| {
        NSPoint::new(button.origin.x + left, middle(button, size))
    });
}

fn middle(around: NSRect, size: NSSize) -> f64 {
    around.origin.y + (around.size.height - size.height) / 2.0
}

fn money(screen: &mut Screen, money: u32, window: NSSize, measure: &Measure) {
    let strip = height(window);
    let under_rows = ROWS_TOP + ROWS_ABOVE_MONEY * ROW_STEP + TextStyle::Money.line_height() / 2.0;
    let centre = window.height - strip + (strip * MONEY_AT).max(under_rows);
    screen.add_text(format!("${money}"), TextStyle::Money, measure, |size| {
        NSPoint::new(
            ((window.width - size.width) / 2.0).round(),
            (centre - size.height / 2.0).round(),
        )
    });
}
