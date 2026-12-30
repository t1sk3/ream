//! Where the window opens. The interface library does not count the title bar,
//! so the status bar could end up below the screen.

use gpui_kit::{App, Bounds, Pixels, Size, WindowBounds, point, px, size};

/// Without the title bar.
const USUAL: Size<Pixels> = size(px(1536.), px(1095.));
/// The title bar of the system, which macOS and Windows add to the height.
const TITLE_BAR: Pixels = px(32.);

/// `None` leaves it to the system, as Wayland wants it.
pub fn first_place(cx: &App) -> Option<WindowBounds> {
    let screen = cx.primary_display()?;
    Some(WindowBounds::Windowed(place_in(screen.visible_bounds())))
}

/// In the middle of `free`, the part of the screen beside the menu bar, the
/// Dock or the taskbar. The title bar goes on top of the height.
fn place_in(free: Bounds<Pixels>) -> Bounds<Pixels> {
    let room = size(free.size.width, free.size.height - TITLE_BAR);
    let window = USUAL.min(&room);
    let left = room - window;
    let origin = free.origin + point(left.width / 2., left.height / 2.);
    Bounds::new(origin, window)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_is_on_the_screen_with_its_title_bar() {
        for (x, y, width, height) in [
            // A MacBook with the Dock hidden, and with the Dock below.
            (0., 39., 1800., 1130.),
            (0., 39., 1800., 1050.),
            // A small laptop, with the Dock on the left.
            (70., 25., 1210., 775.),
            // Windows, with the taskbar below.
            (0., 0., 1920., 1040.),
            (0., 0., 3840., 2112.),
        ] {
            let free = Bounds::new(point(px(x), px(y)), size(px(width), px(height)));
            let window = place_in(free);
            assert!(window.left() >= free.left() && window.right() <= free.right());
            assert!(window.top() >= free.top());
            assert!(window.bottom() + TITLE_BAR <= free.bottom(), "{window:?}");
        }
        // A large screen does not make it larger.
        let large = Bounds::new(point(px(0.), px(0.)), size(px(3840.), px(2112.)));
        assert_eq!(place_in(large).size, USUAL);
    }
}
