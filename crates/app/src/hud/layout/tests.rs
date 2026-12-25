use game::Tool;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use sim::troops::TroopKind;

use super::*;
use crate::hud::plates::{self, CardPlace};
use crate::hud::screen::Item;
use crate::hud::{CardBar, CardRow, CardState, LegendState, LegendStep, Price, Prices, ShopState};

const WIDE: NSSize = NSSize::new(1440.0, 874.0);
const SMALLEST: NSSize = NSSize::new(640.0, 400.0);

/// A generous guess, so that real texts are not wider.
fn measure(text: &str, style: TextStyle) -> f64 {
    text.chars().count() as f64 * style.font_size() * 0.6
}

fn shop() -> ShopState {
    let price = |tool, text: &str, is_affordable| {
        let text = text.to_string();
        (
            tool,
            Price {
                text,
                is_affordable,
            },
        )
    };
    ShopState {
        money: 183,
        chosen: Some(Tool::Wall),
        prices: Prices(vec![
            price(Tool::Troop(TroopKind::Garrison), "$30-$300", true),
            price(Tool::Troop(TroopKind::Mortar), "$200", false),
            price(Tool::Troop(TroopKind::Depot), "$150", true),
            price(Tool::Zone, "$1/м", true),
        ]),
    }
}

fn preparation() -> HudState {
    let price = |text: &str| {
        Some(Price {
            text: text.to_string(),
            is_affordable: true,
        })
    };
    HudState::Preparation(PreparationState {
        shop: shop(),
        wave: "Волна 2 из 3".to_string(),
        repair: price("$1234"),
        refill: price("$4321"),
        coverage: 17,
        largest_coverage: 30,
        safe: 22,
        are_ranges_shown: false,
        are_heights_shown: true,
        message: Some("Не хватает денег".to_string()),
    })
}

fn battle(speed: Option<Speed>, shop: Option<ShopState>) -> HudState {
    HudState::Battle(BattleState {
        wave: "Волна 2 из 3".to_string(),
        remaining: 81,
        zombies: 570,
        out_of_ammunition: 2,
        speed,
        shop,
        message: None,
    })
}

fn result(is_victory: bool) -> HudState {
    let buttons = if is_victory {
        vec![(HudButton::Next, "Дальше")]
    } else {
        vec![
            (HudButton::Restart, "Переиграть волну"),
            (HudButton::NewGame, "Начать сначала"),
        ]
    };
    HudState::Result(ResultState {
        is_victory,
        lines: vec![
            "Спасено 34% жителей: 1020 из 3000".to_string(),
            "За волну $2000".to_string(),
            "За выживших $1020".to_string(),
        ],
        buttons,
    })
}

/// As long as a card can be.
fn card() -> CardState {
    let row = |name, value: &str| CardRow {
        name,
        value: value.to_string(),
        is_bad: false,
    };
    CardState {
        kind: TroopKind::Garrison,
        title: "Гарнизон, 20 бойцов".to_string(),
        bar: CardBar {
            part: 0.5,
            is_reloading: false,
        },
        rows: vec![
            row("Магазин", "300 из 600"),
            row("Патроны", "1500 из 1800"),
            row("Дальность", "160 м, высота +60"),
            row("Меткость", "60%"),
            row("Стрельба", "20 × 51 в минуту"),
            row("Прочность дома", "100%"),
            row("Стоимость", "$300"),
        ],
        refill: Some(Price {
            text: "$150".to_string(),
            is_affordable: true,
        }),
    }
}

fn legend() -> LegendState {
    let step = |metres: u32| LegendStep {
        color: [0, 0, 0],
        metres: metres.to_string(),
        bonus: "+60".to_string(),
    };
    LegendState {
        tallest: "самый высокий 103 м".to_string(),
        steps: [4, 7, 10, 15, 22, 32, 50, 100].map(step).to_vec(),
    }
}

fn texts(screen: &Screen) -> Vec<(&str, TextStyle)> {
    screen
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Text { text, style, .. } => Some((text.as_str(), *style)),
            Item::Box { .. } => None,
        })
        .collect()
}

fn buttons(screen: &Screen) -> Vec<(HudButton, BoxStyle, NSRect)> {
    screen
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Box {
                frame,
                style,
                button: Some(button),
            } => Some((*button, *style, *frame)),
            _ => None,
        })
        .collect()
}

fn style_of(screen: &Screen, wanted: HudButton) -> Option<BoxStyle> {
    buttons(screen)
        .into_iter()
        .find_map(|(button, style, _)| (button == wanted).then_some(style))
}

fn centre(frame: NSRect) -> NSPoint {
    NSPoint::new(
        frame.origin.x + frame.size.width / 2.0,
        frame.origin.y + frame.size.height / 2.0,
    )
}

fn overlap(a: NSRect, b: NSRect) -> bool {
    a.origin.x < b.origin.x + b.size.width
        && b.origin.x < a.origin.x + a.size.width
        && a.origin.y < b.origin.y + b.size.height
        && b.origin.y < a.origin.y + a.size.height
}

fn assert_nothing_overlaps(state: &HudState, window: NSSize) {
    let mut screen = screen(state, window, &measure);
    let bottom = bottom(state, window);
    let (has_plates, card) = match state {
        HudState::Preparation(_) => (true, card()),
        // In the lowest windows the card covers the census while the shop is open.
        HudState::Battle(battle) => {
            let has_room = battle.shop.is_none() || window.height > 435.0;
            let refill = None;
            (has_room, CardState { refill, ..card() })
        }
        HudState::Result(_) => (false, card()),
    };
    if has_plates {
        let place = CardPlace::Corner {
            above_bottom: bottom.right,
        };
        let card = plates::card(&card, place, window, &measure);
        let legend = plates::legend(&legend(), bottom.left, window, &measure);
        screen.items.extend(card.items);
        screen.items.extend(legend.items);
    }
    let buttons: Vec<_> = buttons(&screen)
        .into_iter()
        .map(|(.., frame)| frame)
        .collect();
    let texts: Vec<_> = screen
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Text { frame, text, .. } => Some((*frame, text)),
            Item::Box { .. } => None,
        })
        .collect();
    for (index, button) in buttons.iter().enumerate() {
        for other in &buttons[index + 1..] {
            assert!(!overlap(*button, *other), "{button:?} and {other:?}");
        }
    }
    for (index, (frame, text)) in texts.iter().enumerate() {
        assert!(frame.origin.x >= 0.0 && frame.origin.x + frame.size.width <= window.width);
        assert!(
            frame.origin.y + frame.size.height <= window.height,
            "{text}"
        );
        for (other, other_text) in &texts[index + 1..] {
            assert!(
                !overlap(*frame, *other),
                "{text} and {other_text} {window:?}"
            );
        }
    }
}

#[test]
fn nothing_overlaps_in_the_smallest_and_in_a_wide_window() {
    // The sizes between are those where the repairs move to a column of their own.
    let widths = (0..=16).map(|step| 640.0 + 50.0 * f64::from(step));
    let between = widths.map(|width| NSSize::new(width, (width * 0.625).floor()));
    for window in between.chain([SMALLEST, WIDE]) {
        for state in [
            preparation(),
            battle(None, Some(shop())),
            battle(Some(Speed::Normal), None),
            result(true),
            result(false),
        ] {
            assert_nothing_overlaps(&state, window);
        }
    }
}

#[test]
fn the_column_of_repairs_lists_only_what_there_is_to_do() {
    let HudState::Preparation(mut state) = preparation() else {
        unreachable!()
    };
    state.refill = None;
    let screen_of =
        |state: &PreparationState| screen(&HudState::Preparation(state.clone()), WIDE, &measure);

    let one = screen_of(&state);
    assert!(texts(&one).contains(&("РЕМОНТ", TextStyle::Header)));
    assert!(style_of(&one, HudButton::RepairAll).is_some());
    assert_eq!(style_of(&one, HudButton::RefillAll), None);

    state.repair = None;
    let none = screen_of(&state);
    assert!(!texts(&none).contains(&("РЕМОНТ", TextStyle::Header)));
    assert_eq!(style_of(&none, HudButton::RepairAll), None);
}

#[test]
fn each_button_of_a_result_is_found_under_its_middle() {
    for is_victory in [true, false] {
        for window in [SMALLEST, WIDE] {
            let screen = screen(&result(is_victory), window, &measure);
            let buttons = buttons(&screen);

            assert_eq!(buttons.len(), if is_victory { 1 } else { 2 });
            for (button, _, frame) in buttons {
                assert_eq!(screen.button_at(centre(frame)), Some(button));
                assert_is_inside(frame, window);
            }
        }
    }
}

#[test]
fn preparation_tells_the_coverage_the_prices_and_the_money() {
    let screen = screen(&preparation(), WIDE, &measure);
    let texts = texts(&screen);

    for expected in [
        ("МАКС. ПОКРЫТИЕ: 17% ИЗ 30%", TextStyle::Body),
        (
            "ЖИТЕЛИ В БЕЗОПАСНОСТИ: 22% - НАЖМИТЕ Пробел, ЧТОБЫ НАЧАТЬ",
            TextStyle::Green,
        ),
        ("Не хватает денег", TextStyle::Warning),
        ("$30-$300", TextStyle::Price),
        ("$200", TextStyle::Unaffordable),
        ("$183", TextStyle::Money),
        ("ВЫЗОВ", TextStyle::Header),
        ("[Прб] ГОТОВ", TextStyle::Body),
    ] {
        assert!(texts.contains(&expected), "{expected:?}");
    }
}

#[test]
fn each_button_of_the_preparation_is_found_under_its_middle() {
    // Five troops, three buildings, two views, the two repairs, the start and the sale.
    for window in [SMALLEST, WIDE] {
        let screen = screen(&preparation(), window, &measure);
        let buttons = buttons(&screen);

        assert_eq!(buttons.len(), 14);
        for (button, _, frame) in buttons {
            assert_eq!(screen.button_at(centre(frame)), Some(button));
            assert_is_inside(frame, window);
        }
    }
}

#[test]
fn every_troop_can_be_bought_in_battle() {
    for window in [SMALLEST, WIDE] {
        let screen = screen(&battle(None, Some(shop())), window, &measure);
        let buttons = buttons(&screen);

        for kind in TroopKind::ALL {
            let wanted = HudButton::Tool(Tool::Troop(kind));
            let found = buttons.iter().find(|(button, ..)| *button == wanted);
            let &(.., frame) = found.expect("no button");
            assert_eq!(screen.button_at(centre(frame)), Some(wanted));
            assert_is_inside(frame, window);
        }
    }
}

fn assert_is_inside(frame: NSRect, window: NSSize) {
    let right = frame.origin.x + frame.size.width;
    let bottom = frame.origin.y + frame.size.height;
    assert!(frame.origin.x >= 0.0 && right <= window.width, "{frame:?}");
    assert!(
        frame.origin.y >= 0.0 && bottom <= window.height,
        "{frame:?}"
    );
}

#[test]
fn the_square_of_a_troop_belongs_to_its_button() {
    let screen = screen(&preparation(), WIDE, &measure);
    let mark = screen.items.iter().find_map(|item| match item {
        Item::Box {
            frame,
            style: BoxStyle::Mark(TroopKind::Garrison),
            ..
        } => Some(*frame),
        _ => None,
    });

    let button = mark.and_then(|frame| screen.button_at(centre(frame)));
    assert_eq!(
        button,
        Some(HudButton::Tool(Tool::Troop(TroopKind::Garrison)))
    );
}

#[test]
fn the_chosen_tool_stands_out() {
    let screen = screen(&preparation(), WIDE, &measure);

    let style = |tool| style_of(&screen, HudButton::Tool(tool));
    assert_eq!(style(Tool::Wall), Some(BoxStyle::Chosen));
    assert_eq!(style(Tool::Zone), Some(BoxStyle::Button));
}

#[test]
fn the_map_is_free_above_the_strip() {
    let screen = screen(&preparation(), WIDE, &measure);

    assert!(screen.covers(NSPoint::new(700.0, 860.0)));
    assert!(screen.covers(NSPoint::new(720.0, 20.0)));
    assert!(!screen.covers(NSPoint::new(700.0, 400.0)));
    assert_eq!(screen.button_at(NSPoint::new(700.0, 860.0)), None);
}

#[test]
fn battle_shows_who_is_left_and_the_current_speed() {
    let screen = screen(&battle(Some(Speed::Double), None), WIDE, &measure);
    let texts = texts(&screen);

    assert!(texts.contains(&("Осталось жителей 81%", TextStyle::Green)));
    assert!(texts.contains(&("Зомби 570", TextStyle::Body)));
    assert!(!texts.iter().any(|(text, _)| *text == "Пауза"));
    let style = |speed| style_of(&screen, HudButton::Speed(speed));
    assert_eq!(style(Speed::Double), Some(BoxStyle::Green));
    assert_eq!(style(Speed::Normal), Some(BoxStyle::Button));
    assert_eq!(
        style_of(&screen, HudButton::OpenTroops),
        Some(BoxStyle::Troops)
    );
    assert_eq!(style_of(&screen, HudButton::Ready), None);
}

#[test]
fn a_paused_battle_with_the_shop_shows_only_troops_and_money() {
    let screen = screen(&battle(None, Some(shop())), WIDE, &measure);
    let texts = texts(&screen);

    assert!(texts.contains(&("Пауза", TextStyle::Body)));
    assert!(texts.contains(&("Гарнизон", TextStyle::Body)));
    assert!(!texts.iter().any(|(text, _)| *text == "[1]"));
    assert!(texts.contains(&("$183", TextStyle::Money)));
    assert!(!texts.iter().any(|(text, _)| *text == "СТРОЙКА"));
    assert!(
        buttons(&screen)
            .iter()
            .all(|(_, style, _)| *style != BoxStyle::Green)
    );
    assert_eq!(
        style_of(&screen, HudButton::OpenTroops),
        Some(BoxStyle::TroopsOpen)
    );
}

#[test]
fn silent_troops_are_counted_in_red_only_when_there_are_some() {
    let silent = screen(&battle(None, None), WIDE, &measure);
    assert!(texts(&silent).contains(&("Без патронов: 2", TextStyle::Warning)));

    let HudState::Battle(mut state) = battle(None, None) else {
        panic!("not a battle");
    };
    state.out_of_ammunition = 0;
    let armed = screen(&HudState::Battle(state), WIDE, &measure);
    let mut armed_texts = texts(&armed).into_iter();
    assert!(!armed_texts.any(|(text, _)| text.starts_with("Без патронов")));
}

#[test]
fn result_tells_who_won_and_offers_to_start_again() {
    for (is_victory, title) in [
        (true, ("ПОБЕДА", TextStyle::Victory)),
        (false, ("ПОРАЖЕНИЕ", TextStyle::Defeat)),
    ] {
        let screen = screen(&result(is_victory), WIDE, &measure);
        let texts = texts(&screen);

        assert!(texts.contains(&title));
        assert!(texts.contains(&("Спасено 34% жителей: 1020 из 3000", TextStyle::Body)));
        let again = if is_victory {
            HudButton::Next
        } else {
            HudButton::Restart
        };
        assert!(style_of(&screen, again).is_some());
    }
}

#[test]
fn the_tip_stays_inside_the_window() {
    for point in [NSPoint::new(10.0, 10.0), NSPoint::new(1435.0, 870.0)] {
        let screen = tip(point, "Гарнизон, 11 бойцов, $165", WIDE, &measure);
        let Some(Item::Box { frame, .. }) = screen.items.first() else {
            panic!("the tip has no plate");
        };

        assert!(frame.origin.x >= 0.0 && frame.origin.x + frame.size.width <= WIDE.width);
        assert!(frame.origin.y >= 0.0 && frame.origin.y + frame.size.height <= WIDE.height);
        assert!(!overlap(*frame, rect(point.x, point.y, 1.0, 1.0)));
    }
}

#[test]
fn the_bar_of_a_card_is_as_long_as_what_is_loaded() {
    let bar = |part| {
        let mut state = card();
        state.bar.part = part;
        let place = CardPlace::Corner { above_bottom: 0.0 };
        let screen = plates::card(&state, place, WIDE, &measure);
        let width = |wanted| {
            screen.items.iter().find_map(|item| match item {
                Item::Box { frame, style, .. } if *style == wanted => Some(frame.size.width),
                _ => None,
            })
        };
        (width(BoxStyle::Bar), width(BoxStyle::BarTrack).unwrap())
    };

    let (half, track) = bar(0.5);
    assert_eq!(half, Some((track / 2.0).round()));
    assert_eq!(bar(1.0).0, Some(track.round()));
    assert_eq!(bar(0.0).0, None);
}

#[test]
fn only_a_pinned_card_has_a_button_and_both_tell_the_price_of_a_refill() {
    let corner = CardPlace::Corner { above_bottom: 87.0 };
    let pinned = plates::card(&card(), corner, SMALLEST, &measure);
    let [(button, _, frame)] = buttons(&pinned)[..] else {
        panic!("expected one button");
    };
    assert_eq!(button, HudButton::Refill);
    assert_eq!(pinned.button_at(centre(frame)), Some(button));
    assert!(texts(&pinned).contains(&("Пополнить, $150", TextStyle::Body)));

    let cursor = CardPlace::Cursor(NSPoint::new(630.0, 390.0));
    let hovered = plates::card(&card(), cursor, SMALLEST, &measure);
    assert!(buttons(&hovered).is_empty());
    assert!(texts(&hovered).contains(&("$150", TextStyle::Body)));
    let Some(Item::Box { frame, .. }) = hovered.items.first() else {
        panic!("the card has no plate");
    };
    assert_is_inside(*frame, SMALLEST);
}
