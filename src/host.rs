//! ブラウザの中(wasm)では、ネットもffmpegも使えない。ほしいものを書き出して一度終わり、ページにそろえてもらってから動き直す
use std::{
    cell::RefCell,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

pub const WASM: bool = cfg!(target_family = "wasm");
/// 「ほしいものを書き出した」という終わり方
const RETRY_CODE: i32 = 75;
thread_local!(static WANTED: RefCell<String> = const { RefCell::new(String::new()) });

/// ほしいものを1つ頼む。1行に1つ、タブで区切る
///   ito 置く所 URL 範囲    … 取ってきて、そのまま置く
///   oto 置く所 元 速さ     … 音のファイルを波形にほどいて置く (速さ0は、ファイルに書いてある速さのまま)
///   gm 名前                … サウンドフォントを sound_dir/ にそろえる
pub fn want(x: &[&str]) {
    WANTED.with_borrow_mut(|h| *h += &(x.join("\t") + "\n"))
}
/// 頼んだものがそろうまで待つ (ここで終わって、はじめから動き直す)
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
/// まだ取っていないものを、まとめて頼む
pub fn want_all(u: &[String]) {
    for u in u.iter().filter(|u| !crate::assets::exists(u)) {
        crate::assets::want_url(u);
    }
    wait_if_wanted()
}

/// How many notes are finished, out of how many. Only the browser version shows this
static PROGRESS: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];
pub fn start_progress(total: usize) {
    PROGRESS[0].store(0, Relaxed);
    PROGRESS[1].store(total, Relaxed)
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
