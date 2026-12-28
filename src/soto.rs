//! ブラウザの中(wasm)では、ネットもffmpegも使えない。ほしいものを書き出して一度終わり、ページにそろえてもらってから動き直す
use std::cell::RefCell;

pub const WASM: bool = cfg!(target_family = "wasm");
/// 「ほしいものを書き出した」という終わり方
const MATSU: i32 = 75;
thread_local!(static HOSHII: RefCell<String> = const { RefCell::new(String::new()) });

/// ほしいものを1つ頼む。1行に1つ、タブで区切る
///   ito 置く所 URL 範囲    … 取ってきて、そのまま置く
///   oto 置く所 元 速さ     … 音のファイルを波形にほどいて置く (速さ0は、ファイルに書いてある速さのまま)
///   gm 名前                … サウンドフォントを sozai/ にそろえる
pub fn tanomu(x: &[&str]) {
    HOSHII.with_borrow_mut(|h| *h += &(x.join("\t") + "\n"))
}
/// 頼んだものがそろうまで待つ (ここで終わって、はじめから動き直す)
pub fn matsu() -> ! {
    std::fs::create_dir_all("cache").unwrap();
    std::fs::write("cache/hoshii", HOSHII.take()).unwrap();
    std::process::exit(MATSU)
}
pub fn matsu_nara() {
    if HOSHII.with_borrow(|h| !h.is_empty()) {
        matsu()
    }
}
/// まだ取っていないものを、まとめて頼む
pub fn matomete(u: &[String]) {
    for u in u.iter().filter(|u| !crate::buhin::aru(u)) {
        crate::buhin::tanomu_ito(u);
    }
    matsu_nara()
}
