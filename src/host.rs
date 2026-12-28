//! In the browser (wasm) there is no network, and the page already knows how to decode audio. rekodo writes down what it needs and stops, the page gets it, and rekodo starts again
use std::{
    cell::RefCell,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

pub const WASM: bool = cfg!(target_family = "wasm");
/// The exit code for "I wrote down what I need"
const RETRY_CODE: i32 = 75;
thread_local!(static WANTED: RefCell<String> = const { RefCell::new(String::new()) });

/// Asks for one thing. One per line, separated by tabs
///   fetch PATH URL RANGE           download it and store it as it is
///   decode PATH SOURCE RATE LABEL  decode an audio file to samples (rate 0 keeps the rate written in the file)
///   font NAME                      put a soundfont into sound_dir/
pub fn want(x: &[&str]) {
    WANTED.with_borrow_mut(|h| *h += &(x.join("\t") + "\n"))
}
/// Waits for everything asked for (stops here and starts over from the beginning)
pub fn wait() -> ! {
    std::fs::create_dir_all("cache").unwrap();
    std::fs::write("cache/wanted", WANTED.take()).unwrap();
    std::process::exit(RETRY_CODE)
}
pub fn wait_if_wanted() {
    if WANTED.with_borrow(|h| !h.is_empty()) {
        wait()
    }
}
/// Asks for everything that is not here yet, all at once
pub fn want_all(u: &[String]) {
    for u in u.iter().filter(|u| !crate::assets::is_cached(u)) {
        crate::assets::want_url(u);
    }
    wait_if_wanted()
}

/// How many of the changed notes are finished, out of how many in the whole song. Only the browser version shows this
static PROGRESS: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];
pub fn start_progress() {
    PROGRESS[0].store(0, Relaxed);
    PROGRESS[1].store(0, Relaxed)
}
pub fn add_work(n: usize) {
    PROGRESS[1].fetch_add(n, Relaxed);
    if WASM {
        eprintln!("\x01{} {}", PROGRESS[0].load(Relaxed), PROGRESS[1].load(Relaxed))
    }
}
/// The page reads lines that start with \x01 from stderr as "finished total"
pub fn add_progress(n: usize) {
    if WASM && n > 0 {
        let total = PROGRESS[1].load(Relaxed).max(1);
        let a = PROGRESS[0].fetch_add(n, Relaxed).min(total);
        let b = (a + n).min(total);
        if a * 100 / total != b * 100 / total {
            eprintln!("\x01{b} {total}")
        }
    }
}
