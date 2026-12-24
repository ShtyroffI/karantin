//! The panel of the defence: it shows what it is told and finds the button under a point.
//! It knows no rules of the game.

mod draw;
mod layout;
mod screen;
mod strip;

use game::Tool;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::NSView;
use objc2_foundation::{NSPoint, NSSize};

use crate::world_clock::Speed;
use draw::Painter;
use screen::Screen;

/// What a click on the panel asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudButton {
    Tool(Tool),
    ShowRanges,
    Ready,
    SellAll,
    Restart,
    Speed(Speed),
    OpenTroops,
    RepairAll,
    RefillAll,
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

/// Points are in macOS units from the top left of the window.
pub struct Hud {
    painter: Painter,
    shown: Option<(HudState, NSSize)>,
    panel: Drawing,
    tip: Drawing,
    shown_tip: Option<(NSPoint, String)>,
}

/// A part of the panel and the views that show it.
#[derive(Default)]
struct Drawing {
    screen: Screen,
    views: Vec<Retained<NSView>>,
}

impl Hud {
    pub fn new(window_view: &NSView, thread: MainThreadMarker) -> Self {
        Self {
            painter: Painter::new(window_view, thread),
            shown: None,
            panel: Drawing::default(),
            tip: Drawing::default(),
            shown_tip: None,
        }
    }

    /// Meant to be called every frame: draws only when the state or the window size changes.
    pub fn show(&mut self, state: HudState) {
        let size = self.painter.window_size();
        let is_same = self
            .shown
            .as_ref()
            .is_some_and(|(shown, shown_size)| *shown == state && *shown_size == size);
        if is_same {
            return;
        }
        let screen = layout::screen(&state, size, &|text, style| {
            self.painter.text_width(text, style)
        });
        self.painter.replace(&mut self.panel, screen);
        self.shown = Some((state, size));
        // The new views lie over the tip, so it is drawn again.
        let tip = std::mem::take(&mut self.tip.screen);
        self.painter.replace(&mut self.tip, tip);
    }

    pub fn button_at(&self, point: NSPoint) -> Option<HudButton> {
        self.panel.screen.button_at(point)
    }

    /// Over the strip or a plate: the click must not reach the map.
    pub fn covers(&self, point: NSPoint) -> bool {
        self.panel.screen.covers(point)
    }

    /// A small dark plate near the cursor. `None` hides it.
    pub fn show_tip(&mut self, tip: Option<(NSPoint, &str)>) {
        let shown = self.shown_tip.as_ref();
        if shown.map(|(point, text)| (*point, text.as_str())) == tip {
            return;
        }
        self.shown_tip = tip.map(|(point, text)| (point, text.to_owned()));
        let screen = tip.map_or_else(Screen::default, |(point, text)| {
            layout::tip(point, text, self.painter.window_size(), &|text, style| {
                self.painter.text_width(text, style)
            })
        });
        self.painter.replace(&mut self.tip, screen);
    }
}
