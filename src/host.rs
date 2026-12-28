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

thread_local!(static COUNTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
/// Tells the page which sound of the score is being computed, and out of how many
pub fn report(done: usize, total: usize, name: &str) {
    COUNTED.set(done < total);
    if WASM && done < total {
        eprintln!("\x01{done} {total} {name}")
    }
}
/// A slow function starts while the score is read. Nobody knows how many there will be, so this tells the page only how many there were, now and then
pub fn report_call() {
    thread_local!(static LAST: std::cell::Cell<(usize, Option<std::time::Instant>)> = const { std::cell::Cell::new((0, None)) });
    if WASM && !COUNTED.get() {
        let (n, last) = LAST.get();
        let is_time = last.is_none_or(|t| t.elapsed().as_millis() >= 100);
        LAST.set((n + 1, if is_time { Some(std::time::Instant::now()) } else { last }));
        if is_time {
            eprintln!("\x01{} 0 ", n + 1)
        }
    }
}
/// The score has to start over and compute all its sounds right away (see lazy.rs)
pub fn start_over(song: u64) -> ! {
    if WASM {
        std::fs::create_dir_all("cache").unwrap();
        std::fs::write("cache/eager", format!("{song:016x}")).unwrap();
        wait()
    }
    let r = std::env::current_exe()
        .and_then(|x| std::process::Command::new(x).args(std::env::args_os().skip(1)).env("REKODO_EAGER", "1").status());
    std::process::exit(r.ok().and_then(|x| x.code()).unwrap_or(1))
}
pub fn is_eager(song: u64) -> bool {
    std::env::var_os("REKODO_EAGER").is_some() || WASM && std::fs::read_to_string("cache/eager").is_ok_and(|x| x == format!("{song:016x}"))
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
