//! Fills an empty folder with a made-up diary of a year and its covers, to try the crate without waiting a year: seed FOLDER
use std::path::Path;
use tonearm::{light::Art, mine::Play, shelf};

const NAMES: [(&str, &str); 11] = [("Evening Sun", "The Harbour Four"), ("Low Tide", "Mara Lind"), ("Paper Garden", "Ines Vale"), ("Circles", "Tomas Aare"), ("Copper Wire", "June & the Lamps"), ("Northern Rooms", "Oda Berg"), ("Slow Trains", "Palmer Reed"), ("Glasshouse", "Ines Vale"), ("Salt", "The Harbour Four"), ("Letters Home", "Wim de Graaf"), ("Untitled Pressing", "Nobody You Know")];

/// Writes the year before `today`, and gives it back. The first record is the one that was on a year ago, the last has no cover.
pub fn year(folder: &Path, today: u64) -> Vec<Play> {
    let mut plays: Vec<Play> = (0..340u64).flat_map(|d| (0..(d * 7919) % 5).map(move |j| (d, j, (d / 9 + d * j) as usize % NAMES.len()))).chain([(365, 1, 0), (366, 1, 0)]).map(|(d, j, n)| {
        Play { at: (today - d) * 86400 + 30_000 + j * 9_000, seconds: 240, title: format!("Song {j}"), artist: NAMES[n].1.into(), album: NAMES[n].0.into() }
    }).collect();
    plays.sort_by_key(|p| p.at);
    std::fs::create_dir_all(folder).unwrap();
    std::fs::write(folder.join("diary.txt"), plays.iter().map(Play::line).collect::<String>()).unwrap();
    for (i, (name, artist)) in NAMES.iter().enumerate().take(NAMES.len() - 1) {
        let file = ["sun", "tide", "garden", "mono"][i % 4];
        let im = image::open(format!("{}/tests/covers/{file}.png", env!("CARGO_MANIFEST_DIR"))).unwrap().to_rgb8();
        // the same four pictures in other colours
        let rgb = im.pixels().flat_map(|p| [0, 1, 2].map(|c| p.0[(c + i / 4) % 3])).collect();
        let key = tonearm::mine::record(&tonearm::deck::Track { album: name.to_string(), artist: artist.to_string(), ..Default::default() }).unwrap();
        shelf::keep(&folder.join("covers"), key, &Art { size: im.width() as usize, rgb }).unwrap();
    }
    plays
}

#[allow(dead_code)] // `window` only wants the year
fn main() {
    let folder = std::env::args_os().nth(1).expect("which folder?");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    println!("{} plays", year(Path::new(&folder), now / 86400).len());
}
