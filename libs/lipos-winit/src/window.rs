// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Window`]: the options of a window an app runs in.

use lipos::render::Renderer;
use lipos::{App, IntoNode};
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::window::WindowAttributes;

use crate::host_windows::MakeApp;
use crate::{Error, Host, TEXT_PX};

/// The window an app runs in: title, size and the options a desktop app
/// usually sets. Sizes are logical pixels.
///
/// ```no_run
/// use lipos::prelude::*;
///
/// lipos_winit::Window::new("Settings", (600, 420))
///     .min_size((460, 360))
///     .centered(true)
///     .run(|| Text::new("…"))
///     .unwrap();
/// ```
#[derive(Clone, Debug)]
pub struct Window {
    title: String,
    size: (u32, u32),
    min_size: Option<(u32, u32)>,
    max_size: Option<(u32, u32)>,
    resizable: bool,
    centered: bool,
    position: Option<(i32, i32)>,
    maximized: bool,
    decorations: bool,
    #[cfg_attr(not(windows), allow(dead_code))]
    shadow: bool,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    transparent_titlebar: bool,
    #[cfg_attr(not(feature = "system-appearance"), allow(dead_code))]
    system_font: bool,
    backend: crate::Backend,
}

impl Window {
    /// A resizable `title` window of `size`, placed where the system puts it.
    pub fn new(title: impl Into<String>, size: (u32, u32)) -> Self {
        Self {
            title: title.into(),
            size,
            min_size: None,
            max_size: None,
            resizable: true,
            centered: false,
            position: None,
            maximized: false,
            decorations: true,
            shadow: true,
            transparent_titlebar: false,
            system_font: true,
            backend: crate::Backend::Auto,
        }
    }

    /// `false`: no system title bar or frame — the app draws its own with
    /// `DragRegion`, `ResizeBorder` and `TitleBarButtons`.
    pub fn decorations(mut self, decorations: bool) -> Self {
        self.decorations = decorations;
        self
    }

    /// Whether a window without decorations still casts the system shadow
    /// (Windows; macOS always does; on X11 and Wayland it is the
    /// compositor's choice). On by default.
    pub fn shadow(mut self, shadow: bool) -> Self {
        self.shadow = shadow;
        self
    }

    /// macOS: keep the traffic-light buttons but let the content run under
    /// a transparent title bar (the app draws the rest). Elsewhere nothing.
    pub fn transparent_titlebar(mut self, on: bool) -> Self {
        self.transparent_titlebar = on;
        self
    }

    /// The smallest size the user can resize it to.
    pub fn min_size(mut self, size: (u32, u32)) -> Self {
        self.min_size = Some(size);
        self
    }

    /// The largest size the user can resize it to.
    pub fn max_size(mut self, size: (u32, u32)) -> Self {
        self.max_size = Some(size);
        self
    }

    /// Whether the user can resize it.
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// Centre it on its monitor once its real size is known (after the first
    /// frame). Ignored where apps cannot place windows (Wayland).
    pub fn centered(mut self, centered: bool) -> Self {
        self.centered = centered;
        self
    }

    /// Open it with its outer top-left corner at `position`, in physical
    /// desktop pixels (a saved [`WindowGeometry::position`](crate::WindowGeometry::position)).
    /// Overrides [`centered`](Self::centered). Ignored where apps cannot
    /// place windows (Wayland).
    pub fn position(mut self, position: (i32, i32)) -> Self {
        self.position = Some(position);
        self.centered = false;
        self
    }

    /// Open it maximised.
    pub fn maximized(mut self, maximized: bool) -> Self {
        self.maximized = maximized;
        self
    }

    /// Draw [`run`](Self::run)'s text with the OS's UI font (default `true`,
    /// with the `system-appearance` feature; see [`system_fonts`](crate::system_fonts))
    /// or with the bundled Inter (`false`). [`run_app`](Self::run_app) apps
    /// choose their fonts themselves.
    pub fn system_font(mut self, on: bool) -> Self {
        self.system_font = on;
        self
    }

    /// How frames reach the screen (default [`Backend::Auto`](crate::Backend::Auto)):
    /// the GPU presenter needs the `gpu` feature and falls back to the CPU.
    pub fn backend(mut self, backend: crate::Backend) -> Self {
        self.backend = backend;
        self
    }

    /// Show the tree `root` builds and run until the window is closed (by the
    /// user, or through [`App::close_handle`]). `root` runs once the window
    /// exists. Errors: the event loop could not start, or the window or its
    /// surface could not be made or presented to.
    pub fn run<F, N>(self, root: F) -> Result<(), Error>
    where
        F: FnOnce() -> N + 'static,
        N: IntoNode,
    {
        let host = Host::new();
        host.opener().open(self, root);
        host.run()
    }

    /// Like [`run`](Self::run), but `make` builds the `App` from the window's
    /// renderer, for apps that set it up themselves (a theme, fonts, a
    /// channel, a close handle).
    pub fn run_app<F>(self, make: F) -> Result<(), Error>
    where
        F: FnOnce(Box<dyn Renderer>) -> App + 'static,
    {
        let host = Host::new();
        host.opener().open_app(self, make);
        host.run()
    }

    /// What [`run`](Self::run) builds its `App` with.
    pub(crate) fn maker<F, N>(&self, root: F) -> Box<MakeApp>
    where
        F: FnOnce() -> N + 'static,
        N: IntoNode,
    {
        #[cfg(feature = "system-appearance")]
        if self.system_font {
            return Box::new(move |renderer| {
                let mut app = App::with_fonts(root().into_node(), renderer, crate::system_fonts());
                app.set_font_size(TEXT_PX);
                app
            });
        }
        Box::new(move |renderer| {
            App::new(root().into_node(), renderer).with_font(lipos_fonts::INTER_REGULAR, TEXT_PX)
        })
    }

    pub(crate) fn backend_choice(&self) -> crate::Backend {
        self.backend
    }

    pub(crate) fn is_centered(&self) -> bool {
        self.centered
    }

    pub(crate) fn title(&self) -> &str {
        &self.title
    }

    pub(crate) fn is_maximized(&self) -> bool {
        self.maximized
    }

    pub(crate) fn attributes(&self) -> WindowAttributes {
        let logical = |(w, h): (u32, u32)| LogicalSize::new(w, h);
        let mut a = winit::window::Window::default_attributes()
            .with_title(self.title.clone())
            .with_inner_size(logical(self.size))
            .with_resizable(self.resizable)
            .with_maximized(self.maximized)
            .with_decorations(self.decorations);
        #[cfg(windows)]
        {
            use winit::platform::windows::WindowAttributesExtWindows;
            a = a.with_undecorated_shadow(self.shadow);
        }
        #[cfg(target_os = "macos")]
        if self.transparent_titlebar {
            use winit::platform::macos::WindowAttributesExtMacOS;
            a = a
                .with_titlebar_transparent(true)
                .with_fullsize_content_view(true)
                .with_title_hidden(true);
        }
        if let Some((x, y)) = self.position {
            a = a.with_position(PhysicalPosition::new(x, y));
        }
        if let Some(min) = self.min_size {
            a = a.with_min_inner_size(logical(min));
        }
        if let Some(max) = self.max_size {
            a = a.with_max_inner_size(logical(max));
        }
        a
    }
}

#[cfg(test)]
mod tests {
    use super::Window;
    use winit::dpi::{LogicalSize, PhysicalPosition, Position, Size};

    #[test]
    fn options_become_window_attributes() {
        let a = Window::new("buttre", (600, 420))
            .min_size((460, 360))
            .max_size((1200, 900))
            .resizable(false)
            .attributes();
        assert_eq!(a.title, "buttre");
        assert_eq!(
            a.inner_size,
            Some(Size::Logical(LogicalSize::new(600.0, 420.0)))
        );
        assert_eq!(
            a.min_inner_size,
            Some(Size::Logical(LogicalSize::new(460.0, 360.0)))
        );
        assert_eq!(
            a.max_inner_size,
            Some(Size::Logical(LogicalSize::new(1200.0, 900.0)))
        );
        assert!(!a.resizable);
        assert!(!a.maximized);
        assert!(a.decorations);
        assert_eq!(a.position, None);
        assert!(
            !Window::new("frameless", (300, 200))
                .decorations(false)
                .attributes()
                .decorations
        );
    }

    #[test]
    fn position_and_maximized_become_window_attributes() {
        let w = Window::new("buttre", (600, 420))
            .centered(true)
            .position((-1200, 40))
            .maximized(true);
        let a = w.attributes();
        assert_eq!(
            a.position,
            Some(Position::Physical(PhysicalPosition::new(-1200, 40)))
        );
        assert!(a.maximized);
        assert!(!w.is_centered(), "an explicit position wins over centring");
    }
}
