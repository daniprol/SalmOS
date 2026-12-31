//! The open window: tells `step` what happens, and draws what it returns.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use os_core::display::LEAST_ROOM;
use os_core::{Desktop, Display, OsError};
use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::window::{CursorIcon, Fullscreen, UserAttentionType, Window, WindowId};

use super::access::Access;
use super::dropping::Dropping;
use super::identity::identify;
use super::notify::{Notifier, news};
use super::pace::Pace;
use super::{Clipboard, News, UiEvent, Wake, WindowOptions, input, pixels, screen_error};
use crate::ui::events::{Controller, Input};
use crate::ui::{Hit, Sheet, Themes, hit, layout_desktop, paint};

/// Everything while the window is open.
pub struct Screen<F> {
    options: WindowOptions,
    themes: Themes,
    step: F,
    /// The latest desktop from `step`.
    desktop: Desktop,
    /// It is new since the last tick.
    is_new: bool,
    controller: Controller,
    /// Where the mouse is on the window, in real pixels.
    mouse: PhysicalPosition<f64>,
    /// The scale that the person chose, if any.
    pub wanted: Option<u16>,
    clipboard: Clipboard,
    /// For what a screen reader wants.
    proxy: EventLoopProxy<Wake>,
    dropping: Dropping,
    notifier: Notifier,
    /// The person uses SalmOS, and no other program.
    is_in_front: bool,
    modifiers: ModifiersState,
    /// The part of a logical pixel that the wheel did not turn yet.
    wheel_rest: f64,
    opened_at: Instant,
    pace: Pace,
    shown: Option<Shown>,
    /// The minute that the clock shows.
    minute: u64,
    pub result: Result<(), OsError>,
}

/// The window itself, after winit made it.
struct Shown {
    window: Rc<Window>,
    access: Access,
    surface: Surface<Rc<Window>, Rc<Window>>,
    size: PhysicalSize<u32>,
    display: Display,
    sheet: Sheet,
    /// We asked for full screen.
    is_full: bool,
}

impl Shown {
    /// The window as it is now, on the monitor where it is now.
    fn new_display(&self, wanted: Option<u16>) -> Display {
        let pixels = (self.size.width, self.size.height);
        let monitor = self.window.current_monitor().map(|monitor| monitor.size().into());
        let suited = pixels::suited(monitor, self.window.scale_factor());
        Display::new(pixels, monitor.unwrap_or(pixels), suited, wanted)
    }

    /// Keeps enough room for the desktop when everything gets larger.
    fn make_room(&self) {
        let (w, h) = LEAST_ROOM;
        let scaled = |length| pixels::scaled(length, self.display.scale);
        let least = PhysicalSize::new(scaled(w), scaled(h));
        self.window.set_min_inner_size(Some(least));
        if self.size.width < least.width || self.size.height < least.height {
            let (w, h) = (self.size.width.max(least.width), self.size.height.max(least.height));
            // Windows that fill the screen stay as they are.
            let _ = self.window.request_inner_size(PhysicalSize::new(w, h));
        }
    }
}

impl<F: FnMut(UiEvent) -> Result<News, OsError>> Screen<F> {
    pub fn new(
        options: WindowOptions,
        themes: Themes,
        clipboard: Clipboard,
        proxy: EventLoopProxy<Wake>,
        step: F,
    ) -> Self {
        Screen {
            options,
            themes,
            step,
            desktop: Desktop::default(),
            is_new: false,
            controller: Controller::default(),
            mouse: PhysicalPosition::default(),
            wanted: None,
            clipboard,
            proxy,
            dropping: Dropping::default(),
            notifier: Notifier::start(),
            is_in_front: true,
            modifiers: ModifiersState::empty(),
            wheel_rest: 0.0,
            opened_at: Instant::now(),
            pace: Pace::new(Instant::now()),
            shown: None,
            minute: 0,
            result: Ok(()),
        }
    }

    /// Takes the window off the screen.
    pub fn close(&mut self) {
        self.shown = None;
    }

    fn open(&self, event_loop: &ActiveEventLoop) -> Result<Shown, OsError> {
        let monitor =
            event_loop.primary_monitor().or_else(|| event_loop.available_monitors().next());
        let said = monitor.as_ref().map(|monitor| monitor.scale_factor());
        let monitor = monitor.map(|monitor| monitor.size()).filter(|size| size.width > 0);
        let monitor = monitor.map(Into::into);
        let scale = pixels::suited(monitor, said.unwrap_or(1.0));
        let scale = match (monitor, self.wanted) {
            (Some(monitor), wanted) => Display::new(monitor, monitor, scale, wanted).scale,
            (None, wanted) => wanted.unwrap_or(scale),
        };
        let least = (self.options.width, self.options.height);
        let (width, height) = pixels::window_size(least, scale, monitor);
        let attributes = identify(Window::default_attributes())
            .with_title(&self.options.title)
            // Until the way to a screen reader is there.
            .with_visible(false)
            .with_inner_size(PhysicalSize::new(width, height));
        let window = Rc::new(event_loop.create_window(attributes).map_err(screen_error)?);
        let access = Access::new(event_loop, &window, self.proxy.clone());
        window.set_visible(true);
        window.set_ime_allowed(true);
        let context = Context::new(window.clone()).map_err(screen_error)?;
        let surface = Surface::new(&context, window.clone()).map_err(screen_error)?;
        let size = window.inner_size();
        let (sheet, display) = (Sheet::new(1, 1, 1.0), Display::default());
        let mut shown = Shown { window, access, surface, size, display, sheet, is_full: false };
        shown.display = shown.new_display(self.wanted);
        shown.make_room();
        Ok(shown)
    }

    /// Ends the program's main loop when something can't go on.
    fn check(&mut self, event_loop: &ActiveEventLoop, result: Result<(), OsError>) {
        if result.is_err() {
            self.result = result;
            event_loop.exit();
        }
    }

    fn tell(&mut self, event: UiEvent) -> Result<(), OsError> {
        let News { desktop, found, for_agent, scale, next_tick } = (self.step)(event)?;
        if let Some(wait) = next_tick {
            self.pace.tick_after(Instant::now(), wait);
        }
        if desktop.is_some() || found.is_some() {
            if let Some(new) = &desktop {
                self.tell_computer(new);
            }
            self.is_new |= desktop.is_some();
            self.desktop = desktop.unwrap_or_else(|| std::mem::take(&mut self.desktop));
            if let Some(found) = found {
                self.controller.show_found(found, &self.desktop);
            }
            self.pace.needs_picture();
        }
        if let Some(files) = for_agent {
            self.controller.give_files(files, &self.desktop);
            self.pace.needs_picture();
        }
        if scale == self.wanted {
            return Ok(());
        }
        self.wanted = scale;
        self.tell_size()
    }

    /// While SalmOS is in front, the notice in its corner is enough.
    fn tell_computer(&self, new: &Desktop) {
        let news = news(&self.desktop.notices, &new.notices);
        if self.is_in_front || news.is_empty() {
            return;
        }
        if let Some(shown) = &self.shown {
            shown.window.request_user_attention(Some(UserAttentionType::Informational));
        }
        news.into_iter().for_each(|notice| self.notifier.show(notice.clone()));
    }

    fn tell_size(&mut self) -> Result<(), OsError> {
        let Some(shown) = &mut self.shown else { return Ok(()) };
        // A minimized window can have no size. The desktop keeps the one it had.
        if shown.size.width == 0 || shown.size.height == 0 {
            return Ok(());
        }
        let monitor = shown.window.current_monitor();
        self.pace.follow(monitor.and_then(|it| it.refresh_rate_millihertz()));
        let display = shown.new_display(self.wanted);
        let is_scaled = display.scale != shown.display.scale;
        shown.display = display;
        if is_scaled {
            shown.make_room();
        }
        // Windows doesn't wait between two events while the person pulls at an edge, so ask at once.
        shown.window.request_redraw();
        self.pace.needs_picture();
        self.tell(UiEvent::Resized(display))?;
        // Something else is below the mouse now, although it did not move.
        if is_scaled { self.move_mouse() } else { Ok(()) }
    }

    fn move_mouse(&mut self) -> Result<(), OsError> {
        let scale = self.shown.as_ref().map_or(1.0, |shown| f64::from(shown.display.factor()));
        let logical = |position: f64| (position / scale).floor() as i32;
        let (x, y) = (logical(self.mouse.x), logical(self.mouse.y));
        if self.controller.mouse() == (x, y) {
            return Ok(());
        }
        self.handle(Input::MouseMove { x, y })
    }

    fn tick(&mut self) -> Result<(), OsError> {
        self.pace.ticks(Instant::now());
        if self.shown.is_none() {
            return Ok(());
        }
        if self.look_at_clock() || self.controller.is_waiting() {
            self.pace.needs_picture();
        }
        self.tell(UiEvent::Tick)?;
        if std::mem::take(&mut self.is_new) { self.handle(Input::News) } else { Ok(()) }
    }

    /// Returns whether the clock in the taskbar has to change.
    fn look_at_clock(&mut self) -> bool {
        let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let minute = since_1970.as_secs() / 60;
        if minute == self.minute {
            return false;
        }
        self.minute = minute;
        (self.controller.view.clock, self.controller.view.today) = (self.options.clock)();
        true
    }

    /// When the picture goes on by itself, with a tip or an outline.
    fn looks_due(&self) -> impl Iterator<Item = Instant> {
        let due = [self.controller.tip_due_ms(), self.controller.outline_due_ms()];
        due.into_iter().flatten().map(|due| self.opened_at + Duration::from_millis(due))
    }

    fn now_ms(&self) -> u64 {
        self.opened_at.elapsed().as_millis() as u64
    }

    fn handle(&mut self, input: Input) -> Result<(), OsError> {
        if input == Input::paste() && self.paste_files()? {
            return Ok(());
        }
        let now_ms = self.now_ms();
        let Some(shown) = &self.shown else { return Ok(()) };
        let (w, h) = shown.display.room();
        // Typing can change a text without changing anything in the view.
        let is_typing = matches!(input, Input::Key { .. } | Input::Text(_) | Input::Assist(_));
        let mouse = match input {
            Input::MouseMove { x, y } => Some((x, y)),
            _ => None,
        };
        let before = self.controller.view.clone();
        let desktop = self.controller.follow(&self.desktop, now_ms);
        let theme = &*self.themes.of(&desktop);
        let layout = layout_desktop(&desktop, theme, &self.controller.view, w, h);
        let messages = self.clipboard.around(&input.clone(), &mut self.controller, |controller| {
            controller.handle(input, &desktop, &layout, now_ms)
        });
        let is_full = self.controller.view.full_screen;
        if let Some(shown) = self.shown.as_mut().filter(|shown| shown.is_full != is_full) {
            shown.is_full = is_full;
            shown.window.set_fullscreen(is_full.then_some(Fullscreen::Borderless(None)));
        }
        let Some(shown) = &self.shown else { return Ok(()) };
        if let Some((x, y)) = mouse {
            shown.window.set_cursor(cursor_for(hit(&layout, x, y)));
        }
        if is_typing || self.controller.view != before {
            self.pace.needs_picture();
        }
        messages.into_iter().try_for_each(|message| self.tell(UiEvent::Message(message)))?;
        if self.controller.takes_paste() {
            return self.handle(Input::paste());
        }
        self.controller.new_search().map_or(Ok(()), |words| self.tell(UiEvent::Search(words)))
    }

    /// Files or a picture on the clipboard go the same way as those that the person drops. Returns whether there
    /// were some.
    fn paste_files(&mut self) -> Result<bool, OsError> {
        let desktop = self.controller.follow(&self.desktop, self.now_ms());
        let target = self.controller.paste_target(&desktop).filter(|_| self.options.takes_files);
        let Some(target) = target else { return Ok(false) };
        let files = self.clipboard.files();
        if files.is_empty() {
            return Ok(false);
        }
        self.tell(UiEvent::Files { target, files }).map(|()| true)
    }

    /// Shows what would happen with the files that the person holds here, or lets them in.
    fn look_at_files(&mut self) -> Result<(), OsError> {
        let Some(held) = self.dropping.held(Instant::now()) else { return Ok(()) };
        let Some(shown) = &self.shown else { return Ok(()) };
        let scale = f64::from(shown.display.factor());
        let at = self.dropping.pointer().and_then(|pointer| pointer.on(&shown.window));
        let at = at.map(|at| ((at.x / scale).floor() as i32, (at.y / scale).floor() as i32));
        let (w, h) = shown.display.room();
        let before = self.controller.view.held.clone();
        let desktop = self.controller.follow(&self.desktop, self.now_ms());
        let theme = &*self.themes.of(&desktop);
        let layout = layout_desktop(&desktop, theme, &self.controller.view, w, h);
        self.controller.hold_files(held, at, &desktop, &layout);
        let files = self.dropping.take();
        let target = if files.is_empty() { None } else { self.controller.let_go_of_files() };
        if self.controller.view.held != before {
            self.pace.needs_picture();
        }
        target.map_or(Ok(()), |target| self.tell(UiEvent::Files { target, files }))
    }

    fn draw(&mut self) -> Result<(), OsError> {
        let now_ms = self.now_ms();
        // Another window can have been over this one, and then the whole picture is needed again.
        let is_lost = !self.pace.draws(Instant::now());
        let Some(shown) = &mut self.shown else { return Ok(()) };
        let (w, h) = shown.display.room();
        let size = (NonZeroU32::new(shown.size.width), NonZeroU32::new(shown.size.height));
        let (Some(width), Some(height)) = size else { return Ok(()) };
        let scale = shown.display.factor();
        if shown.sheet.size() != (w, h) || shown.sheet.canvas.scale != scale {
            shown.sheet = Sheet::new(w, h, scale);
        }
        let desktop = self.controller.follow(&self.desktop, now_ms);
        let before = shown.sheet.caret;
        let view = &self.controller.view;
        paint(&desktop, &self.themes, view, &mut shown.sheet);
        if shown.access.is_heard() {
            let layout = layout_desktop(&desktop, &self.themes.of(&desktop), view, w, h);
            shown.access.tell(&desktop, &layout, view, scale);
        }
        if let Some(caret) = shown.sheet.caret.filter(|_| shown.sheet.caret != before) {
            // The list of an input method opens at the top of this area, so it has only the lower edge.
            let place = |length: i32| f64::from(length) * f64::from(scale);
            let corner = PhysicalPosition::new(place(caret.x), place(caret.bottom()));
            shown.window.set_ime_cursor_area(corner, PhysicalSize::new(place(caret.w), 1.0));
        }

        shown.surface.resize(width, height).map_err(screen_error)?;
        let buffer = shown.surface.buffer_mut().map_err(screen_error)?;
        shown.window.pre_present_notify();
        pixels::present(&shown.sheet, buffer, (width, height), is_lost).map_err(screen_error)
    }

    fn window_event(&mut self, event: WindowEvent) -> Result<(), OsError> {
        match event {
            WindowEvent::RedrawRequested => return self.draw(),
            WindowEvent::Resized(size) => {
                if let Some(shown) = &mut self.shown {
                    shown.size = size;
                    // The desktop around SalmOS can end full screen too.
                    if shown.is_full && shown.window.fullscreen().is_none() {
                        (shown.is_full, self.controller.view.full_screen) = (false, false);
                    }
                }
                return self.tell_size();
            }
            // It can be on another monitor now, or the person changed how large that one shows things.
            WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. } => {
                let shown = self.shown.as_ref();
                let is_new = shown.is_some_and(|it| it.new_display(self.wanted) != it.display);
                return if is_new { self.tell_size() } else { Ok(()) };
            }
            WindowEvent::Focused(is_in_front) => {
                self.is_in_front = is_in_front;
                return Ok(());
            }
            WindowEvent::HoveredFile(path) if self.options.takes_files => {
                self.dropping.hover(path);
                return Ok(());
            }
            WindowEvent::DroppedFile(path) if self.options.takes_files => {
                self.dropping.drop(path);
                return Ok(());
            }
            WindowEvent::HoveredFileCancelled => {
                self.dropping.leave();
                self.controller.let_go_of_files();
                self.pace.needs_picture();
                return Ok(());
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = position;
                return self.move_mouse();
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
                return self.handle(Input::Mods(input::mods(self.modifiers)));
            }
            _ => {}
        }
        let scale = self.shown.as_ref().map_or(1.0, |shown| f64::from(shown.display.factor()));
        let mods = input::mods(self.modifiers);
        let (x, y) = self.controller.mouse();
        let input = match event {
            WindowEvent::CursorLeft { .. } => Some(Input::MouseLeave),
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. }
                if input::is_right_click(button, self.modifiers) =>
            {
                Some(Input::RightClick { x, y })
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => Some(match state {
                ElementState::Pressed => Input::MouseDown { x, y, mods },
                ElementState::Released => Input::MouseUp { x, y },
            }),
            WindowEvent::MouseWheel { delta, .. } => {
                let turned = self.wheel_rest + input::wheel(delta, scale);
                self.wheel_rest = turned.fract();
                (turned.abs() >= 1.0).then_some(Input::Wheel { dy: turned as i32 })
            }
            // The synthetic ones were pressed in another program, such as the Alt+Tab that led here.
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. }
                if event.state == ElementState::Pressed =>
            {
                input::key(&event.logical_key, event.text.as_deref(), mods, event.repeat)
            }
            WindowEvent::Ime(ime) => input::composed(ime),
            _ => None,
        };
        input.map_or(Ok(()), |input| self.handle(input))
    }
}

impl<F: FnMut(UiEvent) -> Result<News, OsError>> ApplicationHandler<Wake> for Screen<F> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.shown.is_some() {
            return;
        }
        let opened = self.open(event_loop).and_then(|shown| {
            self.shown = Some(shown);
            self.tell_size()
        });
        self.check(event_loop, opened);
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        // It can also be time for a picture only. Then the apps wait for the next tick.
        let is_awake = matches!(cause, StartCause::ResumeTimeReached { .. });
        if is_awake && self.pace.next_tick <= Instant::now() {
            let ticked = self.tick();
            self.check(event_loop, ticked);
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, wake: Wake) {
        let done = match wake {
            Wake::Tick => self.tick(),
            Wake::Asked(asked) => {
                let shown = self.shown.as_mut();
                let assist = shown.and_then(|shown| shown.access.hear(asked.window_event));
                self.pace.needs_picture();
                assist.map_or(Ok(()), |assist| self.handle(Input::Assist(assist)))
            }
        };
        self.check(event_loop, done);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if event == WindowEvent::CloseRequested {
            event_loop.exit();
            return;
        }
        if let Some(shown) = &mut self.shown {
            shown.access.follow(&shown.window, &event);
        }
        let handled = self.window_event(event);
        self.check(event_loop, handled);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let looked = self.look_at_files();
        self.check(event_loop, looked);
        let now = Instant::now();
        if self.looks_due().any(|due| due <= now) {
            self.pace.needs_picture();
        }
        let picture = self.pace.picture_due();
        if let Some(shown) = self.shown.as_ref().filter(|_| picture.is_some_and(|due| due <= now)) {
            shown.window.request_redraw();
        }
        let next = self
            .looks_due()
            .chain(picture)
            .chain(self.dropping.looks_at())
            .filter(|due| *due > now);
        event_loop
            .set_control_flow(ControlFlow::WaitUntil(next.fold(self.pace.next_tick, Instant::min)));
    }
}

fn cursor_for(hit: Option<Hit>) -> CursorIcon {
    match hit {
        Some(Hit::Input { .. } | Hit::Terminal { .. }) => CursorIcon::Text,
        Some(Hit::ResizeCorner { .. }) => CursorIcon::NwseResize,
        Some(Hit::Line { .. }) => CursorIcon::EwResize,
        _ => CursorIcon::Default,
    }
}
