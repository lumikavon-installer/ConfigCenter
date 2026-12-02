//! Local physical window bounds. Normal bounds survive maximize, minimize and tray hiding.
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Bounds {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
}

struct Pending {
    bounds: Option<Bounds>,
    revision: u64,
    stopped: bool,
}

pub struct WindowState {
    pending: Arc<(Mutex<Pending>, Condvar)>,
    path: PathBuf,
}

impl WindowState {
    pub fn attach(window: &WebviewWindow, path: PathBuf) -> Self {
        let restored: Option<Bounds> = std::fs::read(&path)
            .ok()
            .filter(|bytes| bytes.len() <= 4096)
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        if let Some(bounds) = &restored {
            if let Ok(monitors) = window.available_monitors() {
                if let Some(monitor) = monitors
                    .iter()
                    .find(|monitor| {
                        let area = monitor.work_area();
                        visible(
                            bounds,
                            area.position.x,
                            area.position.y,
                            area.size.width,
                            area.size.height,
                        )
                    })
                    .or_else(|| monitors.first())
                {
                    let area = monitor.work_area();
                    let (x, y, width, height) = fit(
                        bounds,
                        area.position.x,
                        area.position.y,
                        area.size.width,
                        area.size.height,
                        monitor.scale_factor(),
                    );
                    let _ = window.set_size(PhysicalSize::new(width, height));
                    let _ = window.set_position(PhysicalPosition::new(x, y));
                }
            }
            if bounds.maximized {
                let _ = window.maximize();
            }
        }
        let initial = restored.or_else(|| {
            let position = window.outer_position().ok()?;
            let size = window.inner_size().ok()?;
            Some(Bounds {
                x: position.x,
                y: position.y,
                width: size.width,
                height: size.height,
                maximized: false,
            })
        });
        let pending = Arc::new((
            Mutex::new(Pending {
                bounds: initial,
                revision: 0,
                stopped: false,
            }),
            Condvar::new(),
        ));
        let writer = pending.clone();
        let writer_path = path.clone();
        std::thread::spawn(move || {
            let (lock, wake) = &*writer;
            let mut written = 0;
            loop {
                let mut state = lock.lock().unwrap_or_else(|error| error.into_inner());
                while !state.stopped && state.revision == written {
                    state = wake.wait(state).unwrap_or_else(|error| error.into_inner());
                }
                if !state.stopped {
                    // Coalesce move/resize events; never write to disk for every mouse movement.
                    let revision = state.revision;
                    let (next, _) = wake
                        .wait_timeout_while(state, Duration::from_millis(350), |state| {
                            !state.stopped && state.revision == revision
                        })
                        .unwrap_or_else(|error| error.into_inner());
                    state = next;
                    if !state.stopped && state.revision != revision {
                        continue;
                    }
                }
                written = state.revision;
                let stopped = state.stopped;
                let bounds = state.bounds.clone();
                if let Some(bounds) = bounds {
                    if let Ok(bytes) = serde_json::to_vec(&bounds) {
                        if let Some(parent) = writer_path.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        let temporary = writer_path.with_extension("json.tmp");
                        if std::fs::write(&temporary, bytes).is_ok() {
                            let _ = std::fs::rename(&temporary, &writer_path);
                        }
                    }
                }
                drop(state);
                if stopped {
                    break;
                }
            }
        });
        let state = Self { pending, path };
        state.capture(window);
        state
    }

    pub fn capture(&self, window: &WebviewWindow) {
        if window.is_minimized().unwrap_or(true) || !window.is_visible().unwrap_or(false) {
            return;
        }
        let Ok(maximized) = window.is_maximized() else {
            return;
        };
        let (lock, wake) = &*self.pending;
        let Ok(mut pending) = lock.lock() else {
            return;
        };
        let bounds = if maximized {
            let Some(mut bounds) = pending.bounds.clone() else {
                return;
            };
            bounds.maximized = true;
            bounds
        } else {
            let (Ok(position), Ok(size)) = (window.outer_position(), window.inner_size()) else {
                return;
            };
            if size.width == 0 || size.height == 0 {
                return;
            }
            Bounds {
                x: position.x,
                y: position.y,
                width: size.width,
                height: size.height,
                maximized: false,
            }
        };
        if pending.bounds.as_ref() != Some(&bounds) {
            pending.bounds = Some(bounds);
            pending.revision += 1;
            wake.notify_one();
        }
    }

    pub fn flush(&self) {
        let (lock, _) = &*self.pending;
        if let Ok(pending) = lock.lock() {
            if let Some(bounds) = &pending.bounds {
                if let Ok(bytes) = serde_json::to_vec(bounds) {
                    // Separate temporary name keeps the debounced writer independent.
                    if let Some(parent) = self.path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let temporary = self.path.with_extension("flush.tmp");
                    if std::fs::write(&temporary, bytes).is_ok() {
                        let _ = std::fs::rename(temporary, &self.path);
                    }
                }
            }
        }
    }
}

impl Drop for WindowState {
    fn drop(&mut self) {
        let (lock, wake) = &*self.pending;
        if let Ok(mut state) = lock.lock() {
            state.stopped = true;
            wake.notify_one();
        }
    }
}

fn visible(bounds: &Bounds, x: i32, y: i32, width: u32, height: u32) -> bool {
    i64::from(bounds.x) + i64::from(bounds.width) >= i64::from(x) + 64
        && i64::from(bounds.x) <= i64::from(x) + i64::from(width) - 64
        && bounds.y >= y
        && i64::from(bounds.y) + 32 <= i64::from(y) + i64::from(height)
}

fn fit(
    bounds: &Bounds,
    x: i32,
    y: i32,
    area_width: u32,
    area_height: u32,
    scale: f64,
) -> (i32, i32, u32, u32) {
    let width = bounds
        .width
        .max((320. * scale) as u32)
        .min(area_width.max(1));
    let height = bounds
        .height
        .max((480. * scale) as u32)
        .min(area_height.max(1));
    let fitted_x = i64::from(bounds.x).clamp(
        i64::from(x),
        i64::from(x) + i64::from(area_width.saturating_sub(width)),
    );
    let fitted_y = i64::from(bounds.y).clamp(
        i64::from(y),
        i64::from(y) + i64::from(area_height.saturating_sub(height)),
    );
    (fitted_x as i32, fitted_y as i32, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removed_monitor_and_negative_coordinates_are_handled() {
        let bounds = Bounds {
            x: -1800,
            y: 100,
            width: 4000,
            height: 2500,
            maximized: false,
        };
        assert!(visible(&bounds, -1920, 0, 1920, 1080));
        let (x, y, w, h) = fit(&bounds, 0, 0, 1920, 1040, 1.);
        assert_eq!((x, y, w, h), (0, 0, 1920, 1040));
    }
}
