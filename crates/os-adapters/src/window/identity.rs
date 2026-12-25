//! How the computer around us knows the window: its icon, and the name that puts it together with
//! the entry in the menu.

use winit::window::{Icon, WindowAttributes};

const PICTURE: &[u8] = include_bytes!("../../../../packaging/salmos.png");

pub fn identify(attributes: WindowAttributes) -> WindowAttributes {
    named(attributes.with_window_icon(icon()))
}

/// Wayland and macOS take the icon from the installed program and ignore this one.
fn icon() -> Option<Icon> {
    let picture = image::load_from_memory(PICTURE).ok()?.into_rgba8();
    let (width, height) = picture.dimensions();
    Icon::from_rgba(picture.into_raw(), width, height).ok()
}

/// The name of the file `packaging/salmos.desktop`.
#[cfg(target_os = "linux")]
fn named(attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::{wayland, x11};
    let attributes = x11::WindowAttributesExtX11::with_name(attributes, "salmos", "salmos");
    wayland::WindowAttributesExtWayland::with_name(attributes, "salmos", "salmos")
}

#[cfg(not(target_os = "linux"))]
fn named(attributes: WindowAttributes) -> WindowAttributes {
    attributes
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_icon_can_be_read() {
        assert!(super::icon().is_some());
    }
}
