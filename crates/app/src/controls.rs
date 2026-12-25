//! Turns keys, mouse and trackpad into camera movement.

use std::collections::HashSet;
use std::time::Duration;

use glam::Vec2;
use render::Camera;
use winit::keyboard::KeyCode;

/// Shown to the player in the game. Keep in step with the code.
pub const DEFENCE_HELP: &str = "\
WASD, стрелки: двигать карту
Левая кнопка: тянуть или ставить
Колесо, два пальца: приблизить
Q и E: повернуть, R и F: наклонить
C: дальность всех войск
H: высота домов
Щелчок по дому с войском: карточка
Esc: убрать инструмент или карточку
T: ползунки разработчика

До боя
1–5: войска
B: зона, Z: стена, G: ворота
Enter: замкнуть зону
Правая кнопка: отменить или продать
Щелчок по стене: починить
Пробел: начать

В бою
Пробел: пауза
1, 2, 3: скорость x1, x2, x4
«Войска»: докупить";

/// Shown to the player in the free city.
pub const FREE_HELP: &str = "\
WASD или стрелки: двигать карту
Левая кнопка мыши: тянуть карту
Колесо или два пальца: приблизить
Q и E: повернуть
R и F: наклонить
Пробел: пауза
1, 2, 3: скорость x1, x2, x4
T: ползунки разработчика";

/// Part of the camera distance passed per second.
const SLIDE_SPEED: f32 = 0.7;
const TURN_SPEED: f32 = 1.4;
const LEAN_SPEED: f32 = 0.9;
/// How strongly one unit of scrolling changes the distance.
const ZOOM_PER_SCROLL: f32 = 0.004;

#[derive(Default)]
pub struct Controls {
    held_keys: HashSet<KeyCode>,
    cursor: Vec2,
    is_dragging: bool,
}

impl Controls {
    pub fn key(&mut self, key: KeyCode, is_pressed: bool) {
        if is_pressed {
            self.held_keys.insert(key);
        } else {
            self.held_keys.remove(&key);
        }
    }

    pub fn mouse_button(&mut self, is_pressed: bool) {
        self.is_dragging = is_pressed;
    }

    /// Forgets everything held. Needed when the window stops receiving events.
    pub fn release_all(&mut self) {
        self.held_keys.clear();
        self.is_dragging = false;
    }

    /// Cursor coordinates run from -1 to 1, `x` to the right and `y` up.
    pub fn cursor_moved(&mut self, cursor: Vec2, camera: &mut Camera) {
        if self.is_dragging {
            camera.drag(self.cursor, cursor);
        }
        self.cursor = cursor;
    }

    /// Positive amounts move closer.
    pub fn scroll(&self, amount: f32, camera: &mut Camera) {
        camera.zoom_at(self.cursor, (-amount * ZOOM_PER_SCROLL).exp());
    }

    pub fn pinch(&self, growth: f32, camera: &mut Camera) {
        camera.zoom_at(self.cursor, (-growth).exp());
    }

    /// Applies the held keys for the time since the previous frame.
    pub fn advance(&self, elapsed: Duration, camera: &mut Camera) {
        use KeyCode::*;
        let seconds = elapsed.as_secs_f32();

        let right = self.axis(&[KeyD, ArrowRight], &[KeyA, ArrowLeft]);
        let forward = self.axis(&[KeyW, ArrowUp], &[KeyS, ArrowDown]);
        let direction = Vec2::new(right, forward).normalize_or_zero();
        if direction != Vec2::ZERO {
            camera.slide(direction * camera.distance() * SLIDE_SPEED * seconds);
        }
        camera.turn(self.axis(&[KeyQ], &[KeyE]) * TURN_SPEED * seconds);
        camera.lean(self.axis(&[KeyF], &[KeyR]) * LEAN_SPEED * seconds);
    }

    fn axis(&self, positive: &[KeyCode], negative: &[KeyCode]) -> f32 {
        let is_held = |keys: &[KeyCode]| keys.iter().any(|key| self.held_keys.contains(key));
        f32::from(is_held(positive)) - f32::from(is_held(negative))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn camera() -> Camera {
        Camera::new(Vec2::splat(4000.0))
    }

    fn target(camera: &Camera) -> Vec2 {
        camera.ground_at(Vec2::ZERO).unwrap()
    }

    #[test]
    fn w_moves_north_until_released() {
        let (mut controls, mut camera) = (Controls::default(), camera());
        controls.key(KeyCode::KeyW, true);
        controls.advance(SECOND, &mut camera);
        let reached = target(&camera);
        assert!(reached.y > 100.0 && reached.x.abs() < 1.0);

        controls.key(KeyCode::KeyW, false);
        controls.advance(SECOND, &mut camera);
        assert_eq!(target(&camera), reached);
    }

    #[test]
    fn opposite_keys_cancel_each_other() {
        let (mut controls, mut camera) = (Controls::default(), camera());
        controls.key(KeyCode::KeyA, true);
        controls.key(KeyCode::ArrowRight, true);
        controls.advance(SECOND, &mut camera);

        assert_eq!(camera, super::tests::camera());
    }

    #[test]
    fn map_moves_only_while_the_button_is_down() {
        let (mut controls, mut camera) = (Controls::default(), camera());
        controls.cursor_moved(Vec2::splat(0.2), &mut camera);
        assert_eq!(camera, super::tests::camera());

        controls.mouse_button(true);
        controls.cursor_moved(Vec2::ZERO, &mut camera);
        assert_ne!(camera, super::tests::camera());
    }

    #[test]
    fn scrolling_up_moves_closer() {
        let (controls, mut camera) = (Controls::default(), camera());
        let before = camera.distance();
        controls.scroll(50.0, &mut camera);

        assert!(camera.distance() < before);
    }

    #[test]
    fn released_controls_do_nothing() {
        let (mut controls, mut camera) = (Controls::default(), camera());
        controls.key(KeyCode::KeyQ, true);
        controls.mouse_button(true);
        controls.release_all();
        controls.advance(SECOND, &mut camera);
        controls.cursor_moved(Vec2::ONE / 2.0, &mut camera);

        assert_eq!(camera, super::tests::camera());
    }
}
