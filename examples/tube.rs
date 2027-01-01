//! Stands in for the app in packaging/tube.mjs: prints what the browser's extension says, and asks the tab what it reads.
use tonearm::tube::LINK;

fn main() {
    LINK.open(|| println!("{}", LINK.tab().map_or("nothing".into(), |t| format!("{} | {} | {} | playing={} film={} length={} at={:.1} | {}", t.title, t.artist, t.album, t.playing, t.film, t.length.as_secs(), t.position().as_secs_f64(), t.script())))).unwrap();
    println!("open");
    std::io::stdin().lines().map_while(Result::ok).for_each(|l| LINK.order(l));
}
