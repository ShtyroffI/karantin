# Карантин

Стратегия-песочница про вспышку зомби на карте реального города. Свой движок на Rust и Metal.

Версия 0.1.0: центр Нижнего Новгорода в 3D с летающей камерой. Людей, зомби и войск пока нет.

## Запуск

Нужен Mac на Apple Silicon и [Rust](https://www.rust-lang.org/tools/install).

```bash
cargo run --release
```

Замер скорости: `cargo run --release -- --measure`. Камера 10 секунд крутится сама, затем игра печатает число кадров и закрывается.

## Управление

| Действие | Клавиши и мышь |
|---|---|
| Двигать карту | WASD, стрелки или мышь с зажатой кнопкой |
| Приблизить | Колесо или два пальца на трекпаде |
| Повернуть | Q и E |
| Наклонить | R и F |

## Устройство

| Часть | За что отвечает |
|---|---|
| `crates/sim` | Модель города и правила игры. О графике не знает |
| `crates/map_import` | Превращает данные OpenStreetMap в карту игры |
| `crates/render` | Рисует город через Metal |
| `crates/app` | Окно, управление, запуск |

## Карта

© [OpenStreetMap contributors](https://www.openstreetmap.org/copyright). Файлы в `assets/maps` доступны по лицензии ODbL 1.0.

Карта собирается из ответов [Overpass API](https://overpass-api.de) в формате JSON (`out geom`):

```bash
cargo run --release -p map_import -- --name "Нижний Новгород" --bounds 56.31,43.945,56.346,44.01 --output assets/maps/nizhny_center.ron INPUT.json
```

## Связь

Вопросы и ошибки: раздел Issues или karantin.game@inbox.ru.

Все права на код защищены, подробности в файле [LICENSE](LICENSE).
