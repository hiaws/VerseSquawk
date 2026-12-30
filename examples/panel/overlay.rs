//! The overlay: a see-through window over the game, which lets every click through. It is an ordinary window that is
//! always on top. It does not touch the game, so the game has to run in Borderless.
use crate::{find_front, frame, serve, Handle, News, Rect, HIDE, HOME, KEEP_PLACE, QUIET, SHOW, TOP};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tao::dpi::LogicalSize;
use tao::event_loop::{EventLoopProxy, EventLoopWindowTarget};
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Window, WindowBuilder};
use wry::http::Request;
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder};

/// From the panel.
#[derive(Deserialize)]
pub struct Settings {
    pub on: bool,
    /// The player drags it now. Only then it takes clicks.
    moving: bool,
    /// Only while this program is in front.
    only_with: Option<String>,
    spot: Option<Spot>,
    /// For the overlay's page, as it is.
    page: Value,
}

/// The corner that stays where it is while the overlay grows and shrinks: the one closest to that of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot { right: bool, bottom: bool, x: i32, y: i32 }

impl Spot {
    fn of(at: Rect, screen: Rect) -> Spot {
        let (right, bottom) = (at.left + at.right > screen.left + screen.right, at.top + at.bottom > screen.top + screen.bottom);
        Spot { right, bottom, x: if right { at.right } else { at.left }, y: if bottom { at.bottom } else { at.top } }
    }

    fn corner(self, (width, height): (i32, i32)) -> (i32, i32) {
        (if self.right { self.x - width } else { self.x }, if self.bottom { self.y - height } else { self.y })
    }
}

/// From its own page.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Wish {
    Hello,
    Size { width: f64, height: f64 },
    Drag,
}

pub struct Overlay {
    page: WebView,
    window: Window,
    set: Settings,
    spot: Spot,
    /// As the page measures itself. Nothing in it: the window is hidden.
    size: (f64, f64),
}

impl Overlay {
    pub fn open(events: &EventLoopWindowTarget<News>, context: &mut WebContext, news: EventLoopProxy<News>, set: Settings) -> Overlay {
        let window = WindowBuilder::new()
            .with_title("VerseSquawk overlay")
            .with_inner_size(LogicalSize::new(250.0, 40.0))
            .with_decorations(false)
            .with_undecorated_shadow(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_visible(false)
            .with_focused(false)
            .with_focusable(false) // the keyboard stays with the game
            .with_skip_taskbar(true)
            .with_always_on_top(true)
            .build(events)
            .expect("Windows can open a window");
        let address = format!("{HOME}overlay.html");
        let own = address.clone();
        let page = WebViewBuilder::new_with_web_context(context)
            .with_transparent(true)
            .with_hotkeys_zoom(false)
            .with_focused(false) // else it takes the keyboard from the game when it opens
            .with_custom_protocol("panel".into(), |_, request| serve(&request))
            .with_navigation_handler(move |url| url == own)
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_ipc_handler(move |request: Request<String>| {
                if let Ok(wish) = serde_json::from_str(request.body()) { let _ = news.send_event(News::Overlay(wish)); }
            })
            .with_url(&address)
            .build(&window)
            .expect("the panel has the same browser part");
        // At first at the right, below what the game has in the corner. A place on a screen that is gone does not count.
        let first = events.primary_monitor().map_or(Spot { right: false, bottom: false, x: 40, y: 200 }, |screen| {
            let (start, size) = (screen.position(), screen.size());
            Spot { right: true, bottom: false, x: start.x + size.width as i32 - 24, y: start.y + size.height as i32 / 5 }
        });
        let there = |spot: &Spot| events.available_monitors().any(|screen| {
            let (start, size) = (screen.position(), screen.size());
            (start.x..=start.x + size.width as i32).contains(&spot.x) && (start.y..=start.y + size.height as i32).contains(&spot.y)
        });
        let spot = set.spot.filter(there).unwrap_or(first);
        let _ = window.set_ignore_cursor_events(!set.moving);
        Overlay { page, window, set, spot, size: (0.0, 0.0) }
    }

    pub fn say(&self, message: &Value) {
        let _ = self.page.evaluate_script(&format!("receive({message})"));
    }

    fn tell(&self) {
        let mut page = self.set.page.clone();
        (page["is"], page["right"]) = ("settings".into(), self.spot.right.into());
        self.say(&page);
    }

    pub fn set(&mut self, set: Settings) {
        if set.moving != self.set.moving { let _ = self.window.set_ignore_cursor_events(!set.moving); }
        self.set = set;
        self.tell();
        self.place();
    }

    pub fn hear(&mut self, wish: Wish, people: &Value) {
        match wish {
            Wish::Hello => { self.tell(); self.say(people) }
            Wish::Size { width, height } => { self.size = (width, height); self.place() }
            Wish::Drag => if self.set.moving { let _ = self.window.drag_window(); }
        }
    }

    /// The player has dragged it. Says where it is now, if that is new.
    pub fn moved(&mut self) -> Option<Spot> {
        if !self.set.moving { return None }
        let (at, screen) = (frame(self.handle())?, self.window.current_monitor()?);
        let (start, size) = (screen.position(), screen.size());
        let new = Spot::of(at, Rect { left: start.x, top: start.y, right: start.x + size.width as i32, bottom: start.y + size.height as i32 });
        if std::mem::replace(&mut self.spot, new) == new { return None }
        self.tell();
        Some(new)
    }

    fn handle(&self) -> Handle {
        self.window.hwnd() as Handle
    }

    /// As large as what is in it, in its corner, and above the game, which may have come to the front since.
    pub fn place(&mut self) {
        let shown = self.size.1 >= 1.0 && (self.set.moving || self.set.only_with.as_ref().is_none_or(|program| find_front().eq_ignore_ascii_case(program)));
        if !shown { return crate::put(self.handle(), TOP, Rect::default(), KEEP_PLACE | QUIET | HIDE) }
        let scale = self.window.scale_factor();
        let size = ((self.size.0 * scale).ceil() as i32, (self.size.1 * scale).ceil() as i32);
        let (x, y) = self.spot.corner(size);
        crate::put(self.handle(), TOP, Rect { left: x, top: y, right: x + size.0, bottom: y + size.1 }, QUIET | SHOW);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_grows_away_from_the_edge_of_the_screen() {
        let screen = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };
        for (at, right, bottom, larger) in [
            (Rect { left: 20, top: 30, right: 270, bottom: 90 }, false, false, (20, 30)),
            (Rect { left: 1650, top: 30, right: 1900, bottom: 90 }, true, false, (1600, 30)),
            (Rect { left: 1650, top: 1000, right: 1900, bottom: 1060 }, true, true, (1600, 860)),
        ] {
            let spot = Spot::of(at, screen);
            assert_eq!((spot.right, spot.bottom), (right, bottom));
            assert_eq!(spot.corner((250, 60)), (at.left, at.top));
            assert_eq!(spot.corner((300, 200)), larger);
        }
    }
}
