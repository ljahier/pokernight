// The four suits as vector shapes, so they never depend on a font's symbols.

use tiny_skia::{
    Path,
    PathBuilder,
    Transform,
};

use crate::cards::Suit;

// The suit `size` px tall, centred on `center`. Shapes are drawn in a 100 x 100
// box.
pub fn path(
    suit: Suit,
    size: f32,
    center: (f32, f32),
) -> Option<Path> {
    let mut shape = PathBuilder::new();
    match suit {
        Suit::Hearts => {
            shape.move_to(50.0, 96.0);
            shape.cubic_to(20.0, 70.0, 0.0, 50.0, 0.0, 30.0);
            shape.cubic_to(0.0, 14.0, 12.0, 4.0, 27.0, 4.0);
            shape.cubic_to(38.0, 4.0, 46.0, 10.0, 50.0, 20.0);
            shape.cubic_to(54.0, 10.0, 62.0, 4.0, 73.0, 4.0);
            shape.cubic_to(88.0, 4.0, 100.0, 14.0, 100.0, 30.0);
            shape.cubic_to(100.0, 50.0, 80.0, 70.0, 50.0, 96.0);
            shape.close();
        }
        Suit::Diamonds => {
            shape.move_to(50.0, 0.0);
            shape.cubic_to(62.0, 18.0, 74.0, 34.0, 90.0, 50.0);
            shape.cubic_to(74.0, 66.0, 62.0, 82.0, 50.0, 100.0);
            shape.cubic_to(38.0, 82.0, 26.0, 66.0, 10.0, 50.0);
            shape.cubic_to(26.0, 34.0, 38.0, 18.0, 50.0, 0.0);
            shape.close();
        }
        Suit::Spades => {
            shape.move_to(50.0, 0.0);
            shape.cubic_to(80.0, 26.0, 100.0, 44.0, 100.0, 62.0);
            shape.cubic_to(100.0, 77.0, 89.0, 86.0, 75.0, 86.0);
            shape.cubic_to(65.0, 86.0, 57.0, 81.0, 53.0, 74.0);
            shape.cubic_to(54.0, 86.0, 59.0, 94.0, 68.0, 100.0);
            shape.line_to(32.0, 100.0);
            shape.cubic_to(41.0, 94.0, 46.0, 86.0, 47.0, 74.0);
            shape.cubic_to(43.0, 81.0, 35.0, 86.0, 25.0, 86.0);
            shape.cubic_to(11.0, 86.0, 0.0, 77.0, 0.0, 62.0);
            shape.cubic_to(0.0, 44.0, 20.0, 26.0, 50.0, 0.0);
            shape.close();
        }
        Suit::Clubs => {
            shape.push_circle(50.0, 25.0, 22.0);
            shape.push_circle(24.0, 60.0, 22.0);
            shape.push_circle(76.0, 60.0, 22.0);
            shape.move_to(46.0, 50.0);
            shape.cubic_to(46.0, 76.0, 42.0, 90.0, 31.0, 100.0);
            shape.line_to(69.0, 100.0);
            shape.cubic_to(58.0, 90.0, 54.0, 76.0, 54.0, 50.0);
            shape.close();
        }
    }
    let scale = size / 100.0;
    shape.finish()?.transform(
        Transform::from_translate(center.0, center.1)
            .pre_scale(scale, scale)
            .pre_translate(-50.0, -50.0),
    )
}

pub fn is_red(suit: Suit) -> bool { matches!(suit, Suit::Hearts | Suit::Diamonds) }
