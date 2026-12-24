//! The menu of the developer: sliders that turn the numbers of the balance while the game runs.

use game::{START_MONEY, WAVES};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSPoint, NSPointInRect, NSRange, NSString};
use sim::barriers::WALL_STRENGTH;
use sim::crowd::{FIRST_INFECTED, SLOWEST_TURN, ZOMBIE_HASTE};
use sim::knob::Knob;
use sim::troops::TroopKind::{Garrison, Mortar, Sniper, Turret};

use crate::overlay::{MARGIN, activate, panel, text};

/// Below the frame rate.
const TOP: f64 = 36.0;
const SLIDER_WIDTH: f64 = 130.0;
/// The widest value fits, so that the menu keeps its size.
const VALUE_WIDTH: f64 = 60.0;
const ROW_SPACING: f64 = 1.0;

/// What the menu asks of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuRequest {
    /// Some number has changed.
    ShowNumbers,
    NewGame,
}

struct Setting {
    name: &'static str,
    knob: &'static Knob,
    lowest: f32,
    highest: f32,
    step: f32,
    show: fn(f32) -> String,
}

/// Read by the battle at every step.
fn battle_settings() -> Vec<Setting> {
    let percent = |value: f32| format!("{:.0}%", value * 100.0);
    let metres = |value: f32| format!("{value:.0} м");
    let rate = |value: f32| format!("{value:.2}/с");
    let seconds = |value: f32| format!("{value:.0} с");
    let count = |value: f32| format!("{value:.0}");
    let times = |value: f32| format!("x{value:.2}");
    let setting = |name, knob, [lowest, highest, step]: [f32; 3], show| Setting {
        name,
        knob,
        lowest,
        highest,
        step,
        show,
    };
    vec![
        setting(
            "Гарнизон: меткость",
            Garrison.accuracy(),
            [0.1, 1.0, 0.05],
            percent,
        ),
        setting(
            "Гарнизон: дальность",
            Garrison.farthest(),
            [30.0, 200.0, 5.0],
            metres,
        ),
        setting(
            "Гарнизон: выстрелов",
            Garrison.shots_per_second(),
            [0.1, 2.0, 0.05],
            rate,
        ),
        setting(
            "Турель: меткость",
            Turret.accuracy(),
            [0.1, 1.0, 0.05],
            percent,
        ),
        setting(
            "Турель: дальность",
            Turret.farthest(),
            [30.0, 200.0, 5.0],
            metres,
        ),
        setting(
            "Снайпер: выстрелов",
            Sniper.shots_per_second(),
            [0.1, 3.0, 0.05],
            rate,
        ),
        setting(
            "Миномёт: выстрелов",
            Mortar.shots_per_second(),
            [0.05, 1.0, 0.05],
            rate,
        ),
        setting(
            "Стены: держат одного",
            &WALL_STRENGTH,
            [20.0, 600.0, 10.0],
            seconds,
        ),
        setting("Зомби: скорость", &ZOMBIE_HASTE, [0.5, 2.5, 0.05], times),
        setting(
            "Зомби: превращение до",
            &SLOWEST_TURN,
            [2.0, 60.0, 1.0],
            seconds,
        ),
        setting(
            "Зомби: в начале вспышки",
            &FIRST_INFECTED,
            [1.0, 50.0, 1.0],
            count,
        ),
    ]
}

/// Read when a wave is prepared or paid for.
fn wave_settings() -> Vec<Setting> {
    let money = |value: f32| format!("${value:.0}");
    let count = |value: f32| format!("{value:.0}");
    let mut settings = vec![Setting {
        name: "Деньги на старте",
        knob: &START_MONEY,
        lowest: 500.0,
        highest: 20_000.0,
        step: 250.0,
        show: money,
    }];
    let rewards = ["Награда за волну 1", "Награда за волну 2"];
    let rewards = rewards.into_iter().zip(&WAVES);
    settings.extend(rewards.filter_map(|(name, wave)| {
        wave.reward.as_ref().map(|knob| Setting {
            name,
            knob,
            lowest: 0.0,
            highest: 20_000.0,
            step: 250.0,
            show: money,
        })
    }));
    let names = [
        "Жителей в волне 1",
        "Жителей в волне 2",
        "Жителей в волне 3",
    ];
    settings.extend(names.into_iter().zip(&WAVES).map(|(name, wave)| Setting {
        name,
        knob: &wave.residents,
        lowest: 500.0,
        highest: 20_000.0,
        step: 500.0,
        show: count,
    }));
    settings
}

impl Setting {
    /// The nearest value that the menu can give.
    fn rounded(&self, value: f32) -> f32 {
        ((value / self.step).round() * self.step).clamp(self.lowest, self.highest)
    }
}

struct Row {
    setting: Setting,
    slider: Retained<NSSlider>,
    value: Retained<NSTextField>,
    /// Where the slider stood when it was looked at last.
    seen: f64,
}

impl Row {
    fn new(setting: Setting, thread: MainThreadMarker) -> Self {
        let slider = NSSlider::new(thread);
        slider.setMinValue(setting.lowest.into());
        slider.setMaxValue(setting.highest.into());
        slider.setControlSize(NSControlSize::Small);
        // Keyboard events must keep going to the game.
        slider.setRefusesFirstResponder(true);
        let mut row = Self {
            setting,
            slider,
            value: text("", thread),
            seen: 0.0,
        };
        row.show_knob();
        row
    }

    fn show_knob(&mut self) {
        let value = self.setting.knob.get();
        self.slider.setDoubleValue(value.into());
        self.seen = self.slider.doubleValue();
        self.show_value();
    }

    fn show_value(&self) {
        let value = (self.setting.show)(self.setting.knob.get());
        self.value.setStringValue(&NSString::from_str(&value));
    }

    /// Tells whether the slider has been moved.
    fn follow_slider(&mut self) -> bool {
        let place = self.slider.doubleValue();
        if place == self.seen {
            return false;
        }
        self.seen = place;
        self.setting.knob.set(self.setting.rounded(place as f32));
        self.show_value();
        true
    }
}

/// Hidden until it is asked for.
pub struct DevMenu {
    plate: Retained<NSVisualEffectView>,
    rows: Vec<Row>,
    reset: Retained<NSButton>,
    new_game: Retained<NSButton>,
}

impl DevMenu {
    pub fn new(window_view: &NSView, thread: MainThreadMarker) -> Self {
        let rows = |settings: Vec<Setting>| -> Vec<Row> {
            let settings = settings.into_iter();
            settings.map(|setting| Row::new(setting, thread)).collect()
        };
        let (battle, waves) = (rows(battle_settings()), rows(wave_settings()));
        let reset = push_button("Сбросить числа", thread);
        let new_game = push_button("Начать сначала", thread);

        let mut lines = vec![title("БОЙ: действует сразу", thread)];
        lines.extend(battle.iter().map(|row| line(row, thread)));
        lines.push(title("ВОЛНЫ: со следующей подготовки", thread));
        lines.extend(waves.iter().map(|row| line(row, thread)));
        lines.push(NSArray::from_retained_slice(&[
            as_view(reset.clone()),
            as_view(new_game.clone()),
        ]));
        let grid = NSGridView::gridViewWithViews(&NSArray::from_retained_slice(&lines), thread);
        // A title must not make the column of the names wider.
        let whole_row = NSRange::new(0, 3);
        for title in [0, battle.len() + 1] {
            grid.rowAtIndex(title as isize).mergeCellsInRange(whole_row);
        }
        grid.setRowSpacing(ROW_SPACING);
        grid.columnAtIndex(1).setWidth(SLIDER_WIDTH);
        grid.columnAtIndex(2).setWidth(VALUE_WIDTH);

        let plate = panel(&grid, thread);
        plate.setHidden(true);
        if let Some(layer) = plate.layer() {
            // Over everything added to the window later.
            layer.setZPosition(1.0);
        }
        plate.setTranslatesAutoresizingMaskIntoConstraints(false);
        window_view.addSubview(&plate);
        activate(&[
            plate
                .topAnchor()
                .constraintEqualToAnchor_constant(&window_view.topAnchor(), TOP),
            plate
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&window_view.leadingAnchor(), MARGIN),
        ]);
        Self {
            plate,
            rows: battle.into_iter().chain(waves).collect(),
            reset,
            new_game,
        }
    }

    pub fn toggle(&self) {
        self.plate.setHidden(!self.plate.isHidden());
    }

    /// Points are in macOS units from the top left of the window.
    pub fn covers(&self, point: NSPoint) -> bool {
        !self.plate.isHidden() && NSPointInRect(point, self.plate.frame())
    }

    /// Meant to be called every frame: passes the moved sliders to the game.
    pub fn update(&mut self) -> Option<MenuRequest> {
        if was_pushed(&self.new_game) {
            return Some(MenuRequest::NewGame);
        }
        if was_pushed(&self.reset) {
            for row in &mut self.rows {
                row.setting.knob.reset();
                row.show_knob();
            }
            return Some(MenuRequest::ShowNumbers);
        }
        let mut has_changed = false;
        for row in &mut self.rows {
            has_changed |= row.follow_slider();
        }
        has_changed.then_some(MenuRequest::ShowNumbers)
    }
}

fn as_view(control: Retained<impl AsRef<NSView> + objc2::Message>) -> Retained<NSView> {
    let view: &NSView = (*control).as_ref();
    objc2::Message::retain(view)
}

fn line(row: &Row, thread: MainThreadMarker) -> Retained<NSArray<NSView>> {
    NSArray::from_retained_slice(&[
        as_view(text(row.setting.name, thread)),
        as_view(row.slider.clone()),
        as_view(row.value.clone()),
    ])
}

fn title(content: &str, thread: MainThreadMarker) -> Retained<NSArray<NSView>> {
    let label = text(content, thread);
    label.setTextColor(Some(&NSColor::secondaryLabelColor()));
    NSArray::from_retained_slice(&[as_view(label)])
}

/// It stays pushed until [`was_pushed`] has seen it.
fn push_button(name: &str, thread: MainThreadMarker) -> Retained<NSButton> {
    let button = NSButton::new(thread);
    button.setButtonType(NSButtonType::PushOnPushOff);
    button.setBezelStyle(NSBezelStyle::Push);
    button.setControlSize(NSControlSize::Small);
    button.setTitle(&NSString::from_str(name));
    button.setRefusesFirstResponder(true);
    button
}

fn was_pushed(button: &NSButton) -> bool {
    let is_pushed = button.state() == NSControlStateValueOn;
    if is_pushed {
        button.setState(NSControlStateValueOff);
    }
    is_pushed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_number_lies_on_its_slider() {
        for setting in battle_settings().into_iter().chain(wave_settings()) {
            let value = setting.knob.get();
            let name = setting.name;
            assert!(
                (setting.lowest..=setting.highest).contains(&value),
                "{name}"
            );
        }
    }

    #[test]
    fn a_value_is_rounded_to_a_step_and_kept_in_range() {
        let setting = battle_settings().remove(0);
        assert!((setting.rounded(0.561) - 0.55).abs() < 1e-6);
        assert_eq!(setting.rounded(7.0), 1.0);
        assert_eq!((setting.show)(setting.rounded(0.561)), "55%");
    }
}
