//! One WIC worker for the viewer. Key repeat can replace the waiting path, never queue more decodes.
use super::*;
use std::sync::{Condvar, Mutex};

type Decoded = Result<decode::Img, String>;

#[derive(Default)]
struct Slots {
    pending: Option<PathBuf>,
    result: Option<Decoded>,
}

impl Slots {
    fn request(&mut self, path: PathBuf) {
        self.pending = Some(path);
        self.result = None; // a WM_IMG still in the message queue must not show the previous file
    }

    fn publish(&mut self, result: Decoded) -> bool {
        // Only the worker takes requests. Any pending request supersedes its current decode.
        if self.pending.is_some() {
            return false;
        }
        self.result = Some(result);
        true
    }
}

static SLOTS: Mutex<Slots> = Mutex::new(Slots { pending: None, result: None });
static READY: Condvar = Condvar::new();

pub(super) fn request(path: PathBuf) {
    SLOTS.lock().unwrap().request(path);
    READY.notify_one();
}

pub(super) fn take_result() -> Option<Decoded> {
    SLOTS.lock().unwrap().result.take()
}

pub(super) fn start(hwnd: HWND) {
    let h = hwnd as isize;
    std::thread::spawn(move || {
        decode::com_init();
        loop {
            let path = {
                let slots = SLOTS.lock().unwrap();
                READY.wait_while(slots, |s| s.pending.is_none()).unwrap().pending.take().unwrap()
            };
            let stale = || SLOTS.lock().unwrap().pending.is_some();
            if stale() {
                continue;
            }
            let result = decode::decode(&path.to_string_lossy(), BG, stale).map_err(|e| e.message());
            if SLOTS.lock().unwrap().publish(result) {
                unsafe { PostMessageW(h as HWND, WM_IMG, 0, 0) };
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_repeat_replaces_waiting_paths_and_discards_the_running_decode() {
        let mut slots = Slots::default();
        slots.request("first.jpg".into());
        let _running = slots.pending.take().unwrap();
        for i in 1..=1000 {
            slots.request(format!("{i}.jpg").into());
        }
        assert!(!slots.publish(Err("stale".into())));
        assert!(slots.result.is_none());
        assert_eq!(slots.pending.take(), Some("1000.jpg".into()));
        assert!(slots.publish(Err("latest".into())));
        assert_eq!(slots.result.take().unwrap().err().as_deref(), Some("latest"));
    }

    #[test]
    fn navigation_before_wm_img_discards_the_undelivered_pixels() {
        let mut slots = Slots::default();
        assert!(slots.publish(Ok(decode::Img { w: 1, h: 1, bgra: vec![0; 4] })));
        slots.request("next.jpg".into());
        assert!(slots.result.is_none());
    }
}
