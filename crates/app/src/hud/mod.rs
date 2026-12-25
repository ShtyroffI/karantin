//! The panel of the defence: it shows what it is told and finds the button under a point.
//! It knows no rules of the game.

mod draw;
mod layout;
mod plates;
mod screen;
mod strip;

use game::Tool;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::NSView;
use objc2_foundation::{NSPoint, NSSize};
use sim::troops::TroopKind;

use crate::world_clock::Speed;
use draw::Painter;
use plates::CardPlace;
use screen::Screen;

/// What a click on the panel asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudButton {
    Tool(Tool),
    ShowRanges,
    ShowHeights,
    Ready,
    SellAll,
    Restart,
    Speed(Speed),
    OpenTroops,
    RepairAll,
    RefillAll,
    /// Refill the troop of the pinned card.
    Refill,
    /// Go on to the next wave.
    Next,
    /// Back to the first wave with nothing built.
    NewGame,
}

/// What to show now.
#[derive(Clone, Debug, PartialEq)]
pub enum HudState {
    Preparation(PreparationState),
    Battle(BattleState),
    Result(ResultState),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreparationState {
    pub shop: ShopState,
    /// Which wave this is of how many.
    pub wave: String,
    /// The price of repairing all walls. `None` when nothing is worn.
    pub repair: Option<Price>,
    /// The price of refilling all troops. `None` when they lack nothing.
    pub refill: Option<Price>,
    /// Percent of the area covered by zones.
    pub coverage: u32,
    pub largest_coverage: u32,
    /// Percent of residents inside zones.
    pub safe: u32,
    pub are_ranges_shown: bool,
    pub are_heights_shown: bool,
    /// Why the last action failed, or a warning.
    pub message: Option<String>,
}

/// The money and what can be bought with it.
#[derive(Clone, Debug, PartialEq)]
pub struct ShopState {
    pub money: u32,
    pub chosen: Option<Tool>,
    pub prices: Prices,
}

/// The price to show for each tool. A tool that is not listed shows no price.
#[derive(Clone, Debug, PartialEq)]
pub struct Prices(pub Vec<(Tool, Price)>);

#[derive(Clone, Debug, PartialEq)]
pub struct Price {
    pub text: String,
    /// A price the player cannot pay is red.
    pub is_affordable: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BattleState {
    /// Which wave this is of how many.
    pub wave: String,
    /// Percent of residents still healthy.
    pub remaining: u32,
    pub zombies: usize,
    /// How many shooting troops have nothing left to shoot with.
    pub out_of_ammunition: usize,
    /// `None` during a pause.
    pub speed: Option<Speed>,
    /// `Some` while the strip with troops is open.
    pub shop: Option<ShopState>,
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResultState {
    pub is_victory: bool,
    /// Under the title.
    pub lines: Vec<String>,
    /// From the top.
    pub buttons: Vec<(HudButton, &'static str)>,
}

/// What a troop is, has left and can do.
#[derive(Clone, Debug, PartialEq)]
pub struct CardState {
    pub kind: TroopKind,
    pub title: String,
    pub bar: CardBar,
    pub rows: Vec<CardRow>,
    /// The price of a refill. `None` when nothing is missing or it is not the time.
    pub refill: Option<Price>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardBar {
    /// From 0 to 1.
    pub part: f32,
    pub is_reloading: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CardRow {
    pub name: &'static str,
    pub value: String,
    pub is_bad: bool,
}

/// The scale of heights.
#[derive(Clone, Debug, PartialEq)]
pub struct LegendState {
    pub tallest: String,
    pub steps: Vec<LegendStep>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LegendStep {
    pub color: [u8; 3],
    pub metres: String,
    /// What such a house adds to the range.
    pub bonus: String,
}

/// The small plate that goes along with the cursor.
#[derive(Clone, Debug, PartialEq)]
pub enum Tip {
    Text(String),
    Card(CardState),
}

/// Points are in macOS units from the top left of the window.
pub struct Hud {
    painter: Painter,
    /// How much of the bottom of the window the panel takes, on the left and on the right.
    bottom: layout::Bottom,
    /// From the lowest to the highest.
    panel: Part<HudState>,
    legend: Part<LegendState>,
    pinned: Part<CardState>,
    tip: Part<(NSPoint, Tip)>,
}

/// A part of the panel and the views that show it.
#[derive(Default)]
struct Drawing {
    screen: Screen,
    views: Vec<Retained<NSView>>,
}

/// A drawing and what it was made from, so that nothing unchanged is drawn again.
struct Part<T> {
    drawing: Drawing,
    shown: Option<(T, layout::Bottom, NSSize)>,
}

impl<T> Default for Part<T> {
    fn default() -> Self {
        Self {
            drawing: Drawing::default(),
            shown: None,
        }
    }
}

impl<T: PartialEq> Part<T> {
    fn lowest_view(&self) -> Option<&NSView> {
        self.drawing.views.first().map(|view| &**view)
    }

    /// `above` is the lowest view of the parts that lie over this one.
    fn show(
        &mut self,
        state: Option<T>,
        bottom: layout::Bottom,
        painter: &Painter,
        above: Option<&NSView>,
        make: impl FnOnce(&T, NSSize, &screen::Measure) -> Screen,
    ) {
        let state = state.map(|state| (state, bottom, painter.window_size()));
        if self.shown == state {
            return;
        }
        let measure = |text: &str, style| painter.text_width(text, style);
        let screen = state
            .as_ref()
            .map_or_else(Screen::default, |(state, _, size)| {
                make(state, *size, &measure)
            });
        painter.replace(&mut self.drawing, screen, above);
        self.shown = state;
    }
}

impl Hud {
    pub fn new(window_view: &NSView, thread: MainThreadMarker) -> Self {
        Self {
            painter: Painter::new(window_view, thread),
            bottom: layout::Bottom::default(),
            panel: Part::default(),
            legend: Part::default(),
            pinned: Part::default(),
            tip: Part::default(),
        }
    }

    /// Meant to be called every frame: draws only when the state or the window size changes.
    pub fn show(&mut self, state: HudState) {
        self.bottom = layout::bottom(&state, self.painter.window_size());
        let above = self.legend.lowest_view();
        let above = above.or(self.pinned.lowest_view());
        let above = above.or(self.tip.lowest_view());
        self.panel.show(
            Some(state),
            self.bottom,
            &self.painter,
            above,
            layout::screen,
        );
    }

    /// The scale of heights. `None` hides it.
    pub fn show_legend(&mut self, legend: Option<LegendState>) {
        let above = self.pinned.lowest_view().or(self.tip.lowest_view());
        let above_bottom = self.bottom.left;
        self.legend.show(
            legend,
            self.bottom,
            &self.painter,
            above,
            |legend, window, measure| plates::legend(legend, above_bottom, window, measure),
        );
    }

    /// The card that stays in the corner. `None` hides it.
    pub fn show_pinned(&mut self, card: Option<CardState>) {
        let above = self.tip.lowest_view();
        let place = CardPlace::Corner {
            above_bottom: self.bottom.right,
        };
        self.pinned.show(
            card,
            self.bottom,
            &self.painter,
            above,
            |card, window, measure| plates::card(card, place, window, measure),
        );
    }

    /// A small dark plate near the cursor. `None` hides it.
    pub fn show_tip(&mut self, tip: Option<(NSPoint, Tip)>) {
        self.tip.show(
            tip,
            self.bottom,
            &self.painter,
            None,
            |(cursor, tip), window, measure| match tip {
                Tip::Text(text) => layout::tip(*cursor, text, window, measure),
                Tip::Card(card) => plates::card(card, CardPlace::Cursor(*cursor), window, measure),
            },
        );
    }

    pub fn button_at(&self, point: NSPoint) -> Option<HudButton> {
        let mut screens = self.fixed_screens().into_iter();
        screens.find_map(|screen| screen.button_at(point))
    }

    /// Over the strip or a plate: the click must not reach the map.
    pub fn covers(&self, point: NSPoint) -> bool {
        let mut screens = self.fixed_screens().into_iter();
        screens.any(|screen| screen.covers(point))
    }

    /// Everything but the tip, which runs away from the cursor. From the highest.
    fn fixed_screens(&self) -> [&Screen; 3] {
        [
            &self.pinned.drawing.screen,
            &self.legend.drawing.screen,
            &self.panel.drawing.screen,
        ]
    }
}
