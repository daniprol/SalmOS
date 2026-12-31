//! Where the mouse is while the person drags files here from another program. The window hears nothing about the
//! mouse then, so this asks the computer. `None` where that can't be done, and then the front window counts.

use winit::dpi::PhysicalPosition;
use winit::window::Window;

/// The way to ask. It stays open while the files are over the window.
pub struct Pointer {
    #[cfg(all(unix, not(target_os = "macos")))]
    server: Option<(x11rb::rust_connection::RustConnection, u32)>,
}

impl Pointer {
    #[cfg(all(unix, not(target_os = "macos")))]
    pub fn find() -> Pointer {
        use x11rb::connection::Connection;
        let connected = x11rb::connect(None).ok();
        let server = connected.map(|(connection, screen)| {
            let root = connection.setup().roots[screen].root;
            (connection, root)
        });
        Pointer { server }
    }

    #[cfg(not(all(unix, not(target_os = "macos"))))]
    pub fn find() -> Pointer {
        Pointer {}
    }

    /// In real pixels, from the corner of what the window shows.
    pub fn on(&self, window: &Window) -> Option<PhysicalPosition<f64>> {
        let (x, y) = self.on_screen()?;
        let corner = window.inner_position().ok()?;
        Some(PhysicalPosition::new(f64::from(x - corner.x), f64::from(y - corner.y)))
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn on_screen(&self) -> Option<(i32, i32)> {
        use x11rb::protocol::xproto::ConnectionExt;
        let (connection, root) = self.server.as_ref()?;
        let answer = connection.query_pointer(*root).ok()?.reply().ok()?;
        Some((answer.root_x.into(), answer.root_y.into()))
    }

    #[cfg(windows)]
    fn on_screen(&self) -> Option<(i32, i32)> {
        match mouse_position::mouse_position::Mouse::get_mouse_position() {
            mouse_position::mouse_position::Mouse::Position { x, y } => Some((x, y)),
            mouse_position::mouse_position::Mouse::Error => None,
        }
    }

    /// The Mac counts in points of all its screens together.
    #[cfg(target_os = "macos")]
    fn on_screen(&self) -> Option<(i32, i32)> {
        None
    }
}
