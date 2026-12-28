// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/core/controls.mjs>
//! Names of the note controls, the same as in Strudel's controls.mjs. "name:second:third alias alias" also says where the parts after the first go when a:b is written
use std::{cell::RefCell, collections::HashMap, rc::Rc};
const SPEC: &str = "s:n:gain sound;wt wavetablePosition;wtenv;wtattack wtatt;wtdecay wtdec;wtsustain wtsus;wtrelease wtrel;wtrate;wtsync;wtdepth;wtshape;wtdc;wtskew;warp wavetableWarp;warpattack warpatt;warpdecay warpdec;warpsustain warpsus;warprelease warprel;warprate;warpdepth;warpshape;warpdc;warpskew;warpmode wavetableWarpMode;wtphaserand wavetablePhaseRand;warpenv;warpsync;\
source src;n;i;note:n;accelerate;velocity vel;gain;postgain;amp;bank;chorus;analyze;fft;attack att;decay dec;sustain sus;release rel;hold;bandf:bandq:bpenv bpf bp;bandq bpq;begin;end;loop;loopBegin loopb;loopEnd loope;crush;coarse;tremolo:tremolodepth:tremoloskew:tremolophase trem;tremolosync:tremolodepth:tremoloskew:tremolophase tremsync;tremolodepth tremdepth;tremoloskew tremskew;tremolophase tremphase;tremoloshape tremshape;drive;\
duckorbit duck;duckdepth;duckonset duckons;duckattack duckatt datt;byteBeatExpression bbexpr bb;byteBeatStartTime bbst;channels ch;pw:pwrate:pwsweep;pwrate pwr;pwsweep pws;phaserrate:phaserdepth:phasercenter:phasersweep ph phaser;phasersweep phs;phasercenter phc;phaserdepth phd phasdp;channel;cut;scut stackCut;cutoff:resonance:lpenv ctf lpf lp;lpenv lpe;hpenv hpe;bpenv bpe;lpattack lpa;hpattack hpa;bpattack bpa;lpdecay lpd;hpdecay hpd;bpdecay bpd;lpsustain lps;hpsustain hps;bpsustain bps;lprelease lpr;hprelease hpr;bprelease bpr;ftype;fanchor;\
lprate;lpsync;lpdepth;lpdepthfrequency lpdepthfreq;lpshape;lpdc;lpskew;bprate;bpsync;bpdepth;bpdepthfrequency bpdepthfreq;bpshape;bpdc;bpskew;hprate;hpsync;hpdepth;hpdepthfrequency hpdepthfreq;hpshape;hpdc;hpskew;vib:vibmod vibrato v;noise;vibmod:vib vmod;hcutoff:hresonance:hpenv hpf hp;hresonance hpq;resonance lpq;djf;delay:delaytime:delayfeedback;delayfeedback delayfb dfb;delaytime delayt dt;delaysync delays;lock;detune det;unison;spread;dry;fadeTime fadeOutTime;fadeInTime;freq;\
pattack patt;pdecay pdec;psustain psus;prelease prel;penv;pcurve;panchor;gate gat;leslie;lrate;lsize;activeLabel;label:activeLabel;degree;mtranspose;ctranspose;harmonic;stepsPerOctave;octaveR;nudge;octave oct;orbit o;bus;busgain bgain;overgain;overshape;pan;panspan;pansplay;panwidth;panorient;slide;semitone;voice;chord;dictionary dict;anchor;offset;octaves;mode:anchor;room:size;roomlp rlp;roomdim rdim;roomfade rfade;ir:i iresponse;irspeed;irbegin;roomsize size sz rsize;shape:shapevol;distort:distortvol:distorttype dist;distortvol distvol;distorttype disttype;\
compressor:compressorRatio:compressorKnee:compressorAttack:compressorRelease;compressorKnee;compressorRatio;compressorAttack;compressorRelease;speed;stretch;unit;squiz;vowel;waveloss;density;expression;sustainpedal;fshift;fshiftnote;fshiftphase;triode;krush;kcutoff;octer;octersub;octersubsub;ring;ringf;ringdf;freeze;xsdelay;tsdelay;real;imag;enhance;comb;smear;scram;binshift;hbrick;lbrick;frameRate;frames;hours;minutes;seconds;songPtr;uid;val;cps;clip legato;duration dur;zrand;curve;deltaSlide;pitchJump;pitchJumpTime;znoise;zmod;zcrush;zdelay;zzfx;color:colour colour;\
midichan;midimap;midiport;midicmd;ccn;ccv;ctlNum;nrpnn;nrpv;progNum;sysexid;sysexdata;midibend;miditouch;polyTouch;oschost;oscport;x;y;w;h;angle;r;fill;transient:transsustain;FXrelease FXrel FXr fxr";
/// Real name and the names of its parts
pub type Ks = Rc<Vec<String>>;
thread_local! { static M: RefCell<HashMap<String, Ks>> = RefCell::new({
let mut m = HashMap::new(); let mut put = |ks: Vec<String>, extra: Vec<String>| { let ks = Rc::new(ks); m.insert(ks[0].clone(), ks.clone()); for b in extra { m.insert(b, ks.clone()); } };
for l in SPEC.split(';') { let mut w = l.split(' '); let ks = w.next().unwrap().split(':').map(String::from).collect(); put(ks, w.map(String::from).collect()); }
for (name, extra) in [(&["fmh", "fmi"][..], ""), (&["fmi", "fmh"], "fm"), (&["fmenv"], "fme"), (&["fmattack"], "fmatt"), (&["fmwave"], ""), (&["fmdecay"], "fmdec"), (&["fmsustain"], "fmsus"), (&["fmrelease"], "fmrel")] { for i in 1..=8 { let k = if i == 1 { String::new() } else { i.to_string() }; let mut b = vec![]; if i == 1 { b.push(format!("{}1", name[0])) }
        if !extra.is_empty() { b.push(format!("{extra}{k}")); if i == 1 { b.push(format!("{extra}1")) } } put(name.iter().map(|x| format!("{x}{k}")).collect(), b) } }
for i in 0..=8 { for j in 0..=8 { put(vec![format!("fmi{i}{j}")], vec![format!("fm{i}{j}")]) } } m }) }
pub fn find_control(n: &str) -> Option<Ks> {
    M.with_borrow(|m| m.get(n).cloned())
}
pub fn canonical(n: &str) -> String {
    find_control(n).map_or(n.into(), |k| k[0].clone())
}
/// Added by createParam / registerControl in a score
pub fn add_control(ks: Vec<String>, extra: Vec<String>) {
    M.with_borrow_mut(|m| {
        let ks = Rc::new(ks);
        m.insert(ks[0].clone(), ks.clone());
        for b in extra {
            m.insert(b, ks.clone());
        }
    })
}
#[allow(dead_code)]
pub fn all_names() -> Vec<String> {
    M.with_borrow(|m| m.keys().cloned().collect())
}
