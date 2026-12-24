//! Text and buttons over the city, drawn by macOS in its own font.

use std::fmt;

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSPoint, NSPointInRect, NSString};
use sim::crowd::Census;

use crate::world_clock::Speed;

pub const MARGIN: f64 = 14.0;
const PADDING: f64 = 9.0;
const CORNER_RADIUS: f64 = 8.0;
const FONT_SIZE: f64 = 13.0;

/// Everything in the corner of the window.
#[derive(Clone, Copy, PartialEq)]
pub struct Status {
    pub frame_rate: u32,
    pub census: Census,
    /// `None` during a pause.
    pub speed: Option<Speed>,
}

impl fmt::Display for Status {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        let Census {
            healthy,
            bitten,
            zombies,
            ..
        } = self.census;
        let speed = self.speed.map_or("пауза".to_string(), |speed| {
            format!("скорость x{}", speed.factor())
        });
        write!(
            formatter,
            "{speed}\nздоровых: {healthy}\nукушенных: {bitten}\nзомби: {zombies}\n{}",
            Corner::FrameRate(self.frame_rate)
        )
    }
}

/// The text in the top left corner.
#[derive(Clone, Copy, PartialEq)]
enum Corner {
    /// The free mode shows everything on a plate.
    Status(Status),
    /// The defence shows only the frame rate, in small grey text.
    FrameRate(u32),
}

impl fmt::Display for Corner {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Status(status) => status.fmt(formatter),
            Self::FrameRate(rate) => write!(formatter, "{rate} кадров/с"),
        }
    }
}

pub struct Overlay {
    status: Retained<NSTextField>,
    frame_rate: Retained<NSTextField>,
    shown: Option<Corner>,
    info_button: Retained<NSButton>,
    info: Retained<NSVisualEffectView>,
    panels: [Retained<NSVisualEffectView>; 3],
}

impl Overlay {
    /// `None` when macOS lacks the icon for the button.
    pub fn new(window_view: &NSView, info_text: &str, thread: MainThreadMarker) -> Option<Self> {
        let status = text("", thread);
        let status_panel = panel(&status, thread);
        let info = panel(&text(info_text, thread), thread);
        let info_button = toggle_button("info.circle", "Информация", thread)?;
        let info_button_panel = panel(&info_button, thread);
        info.setHidden(true);
        // The opened information lies over everything added to the window later.
        info.setWantsLayer(true);
        if let Some(layer) = info.layer() {
            layer.setZPosition(1.0);
        }
        let frame_rate = small_grey_text(thread);
        frame_rate.setHidden(true);
        frame_rate.setTranslatesAutoresizingMaskIntoConstraints(false);
        window_view.addSubview(&frame_rate);

        let views = [&status_panel, &info, &info_button_panel];
        for view in views {
            view.setTranslatesAutoresizingMaskIntoConstraints(false);
            window_view.addSubview(view);
        }
        activate(&[
            frame_rate
                .topAnchor()
                .constraintEqualToAnchor_constant(&window_view.topAnchor(), PADDING),
            frame_rate
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&window_view.leadingAnchor(), MARGIN),
            status_panel
                .topAnchor()
                .constraintEqualToAnchor_constant(&window_view.topAnchor(), MARGIN),
            status_panel
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&window_view.leadingAnchor(), MARGIN),
            info_button_panel
                .topAnchor()
                .constraintEqualToAnchor_constant(&window_view.topAnchor(), MARGIN),
            info_button_panel
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&window_view.trailingAnchor(), -MARGIN),
            info.topAnchor()
                .constraintEqualToAnchor_constant(&info_button_panel.bottomAnchor(), PADDING),
            info.trailingAnchor()
                .constraintEqualToAnchor(&info_button_panel.trailingAnchor()),
        ]);
        Some(Self {
            status,
            frame_rate,
            shown: None,
            info_button,
            panels: [status_panel, info_button_panel, info.clone()],
            info,
        })
    }

    pub fn show_status(&mut self, status: Status) {
        self.show_corner(Corner::Status(status));
    }

    /// Takes the place of the status.
    pub fn show_frame_rate(&mut self, frame_rate: u32) {
        self.show_corner(Corner::FrameRate(frame_rate));
    }

    fn show_corner(&mut self, corner: Corner) {
        if self.shown.replace(corner) == Some(corner) {
            return;
        }
        let is_status = matches!(corner, Corner::Status(_));
        let label = if is_status {
            &self.status
        } else {
            &self.frame_rate
        };
        label.setStringValue(&NSString::from_str(&corner.to_string()));
        self.frame_rate.setHidden(is_status);
        let [status_panel, ..] = &self.panels;
        status_panel.setHidden(!is_status);
    }

    /// Tells whether a point of the window, in macOS units from the top left, is under a panel.
    pub fn covers(&self, point: NSPoint) -> bool {
        self.panels
            .iter()
            .any(|panel| !panel.isHidden() && NSPointInRect(point, panel.frame()))
    }

    /// Opens or closes the information after a click on the button.
    pub fn update(&self) {
        let should_hide = self.info_button.state() != NSControlStateValueOn;
        if self.info.isHidden() != should_hide {
            self.info.setHidden(should_hide);
        }
    }
}

pub fn text(content: &str, thread: MainThreadMarker) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(content), thread);
    // SAFETY: the constant is provided by AppKit and never changes.
    let weight = unsafe { NSFontWeightRegular };
    label.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
        FONT_SIZE, weight,
    )));
    label.setTextColor(Some(&NSColor::labelColor()));
    label
}

fn small_grey_text(thread: MainThreadMarker) -> Retained<NSTextField> {
    let label = text("", thread);
    label.setFont(Some(&NSFont::systemFontOfSize(
        NSFont::smallSystemFontSize(),
    )));
    label.setTextColor(Some(&NSColor::secondaryLabelColor()));
    label
}

/// A dark translucent plate around the content.
pub fn panel(content: &NSView, thread: MainThreadMarker) -> Retained<NSVisualEffectView> {
    let panel = NSVisualEffectView::new(thread);
    panel.setMaterial(NSVisualEffectMaterial::HUDWindow);
    panel.setBlendingMode(NSVisualEffectBlendingMode::WithinWindow);
    panel.setState(NSVisualEffectState::Active);
    panel.setWantsLayer(true);
    if let Some(layer) = panel.layer() {
        layer.setCornerRadius(CORNER_RADIUS);
        layer.setMasksToBounds(true);
    }

    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    panel.addSubview(content);
    activate(&[
        content
            .topAnchor()
            .constraintEqualToAnchor_constant(&panel.topAnchor(), PADDING),
        content
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&panel.bottomAnchor(), -PADDING),
        content
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&panel.leadingAnchor(), PADDING),
        content
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&panel.trailingAnchor(), -PADDING),
    ]);
    panel
}

/// A button with an icon from the macOS set. `None` when macOS has no such icon.
fn toggle_button(
    icon: &str,
    description: &str,
    thread: MainThreadMarker,
) -> Option<Retained<NSButton>> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(icon),
        Some(&NSString::from_str(description)),
    )?;
    let button = NSButton::initWithFrame(NSButton::alloc(thread), Default::default());
    button.setButtonType(NSButtonType::PushOnPushOff);
    button.setBordered(false);
    button.setImage(Some(&image));
    button.setTitle(&NSString::new());
    // Keyboard events must keep going to the game after a click.
    button.setRefusesFirstResponder(true);
    Some(button)
}

pub fn activate(constraints: &[Retained<NSLayoutConstraint>]) {
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(constraints));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_tells_the_speed_and_who_is_left() {
        let status = Status {
            frame_rate: 60,
            census: Census {
                healthy: 3,
                bitten: 2,
                zombies: 1,
                dead: 4,
            },
            speed: Some(Speed::Quadruple),
        };
        let paused = Status {
            speed: None,
            ..status
        };

        assert_eq!(
            status.to_string(),
            "скорость x4\nздоровых: 3\nукушенных: 2\nзомби: 1\n60 кадров/с"
        );
        assert!(paused.to_string().starts_with("пауза\n"));
    }

    #[test]
    fn the_defence_shows_only_the_frame_rate() {
        assert_eq!(Corner::FrameRate(60).to_string(), "60 кадров/с");
    }
}
