use std::path::Path;
use std::sync::Arc;
use winit::dpi::LogicalSize;
use winit::event_loop::EventLoop;
use winit::window::{Icon, Window, WindowBuilder};

pub struct WindowManager {
    window: Option<Arc<Window>>,
}

impl WindowManager {
    pub fn new() -> Self {
        Self { window: None }
    }

    pub fn create_window(
        &mut self,
        el: &EventLoop<()>,
        width: u32,
        height: u32,
        title: &str,
        resizable: bool,
        icon: Option<Icon>,
    ) {
        let win = WindowBuilder::new()
            .with_title(title)
            .with_inner_size(LogicalSize::new(width as f64, height as f64))
            .with_min_inner_size(LogicalSize::new(160.0, 120.0))
            .with_resizable(resizable)
            .with_window_icon(icon)
            .build(el)
            .expect("Failed to create winit window");
        self.window = Some(Arc::new(win));
    }

    pub fn set_title(&self, title: &str) {
        if let Some(win) = &self.window {
            win.set_title(title);
        }
    }

    pub fn set_icon_rgba(&self, width: u32, height: u32, rgba: &[u8]) -> bool {
        let Some(win) = &self.window else {
            return false;
        };
        let expected = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        if width == 0 || height == 0 || rgba.len() != expected {
            log::warn!(
                "window: invalid icon RGBA dimensions {}x{} ({} bytes)",
                width,
                height,
                rgba.len()
            );
            return false;
        }
        match Icon::from_rgba(rgba.to_vec(), width, height) {
            Ok(icon) => {
                win.set_window_icon(Some(icon));
                true
            }
            Err(err) => {
                log::warn!("window: failed to build window icon: {err}");
                false
            }
        }
    }

    pub fn load_icon_from_path(path: &Path) -> Option<Icon> {
        let img = image::open(path).ok()?.into_rgba8();
        let (w, h) = img.dimensions();
        Icon::from_rgba(img.into_raw(), w, h).ok()
    }

    pub fn set_icon_from_path(&self, path: &Path) -> bool {
        let Some(win) = &self.window else {
            return false;
        };
        let Some(icon) = Self::load_icon_from_path(path) else {
            log::warn!("window: failed to load icon from {}", path.display());
            return false;
        };
        win.set_window_icon(Some(icon));
        true
    }

    pub fn window(&self) -> Option<Arc<Window>> {
        self.window.clone()
    }

    pub fn is_open(&self) -> bool {
        self.window.is_some()
    }
}
