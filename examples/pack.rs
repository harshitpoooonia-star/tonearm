//! Packs JPEGs for the app, losslessly, and puts each in place of its file: pack PICTURE.jpg... makes PICTURE.lep
//! `pack -u PICTURE.lep...` gives the JPEGs back.
use lepton_jpeg::{EnabledFeatures, SingleThreadPool, decode_lepton, encode_lepton_verify};
use std::{fs, io::Cursor, path::PathBuf};

fn main() {
    let (mut before, mut after) = (0, 0);
    let all: Vec<String> = std::env::args().skip(1).collect();
    let back = all.first().is_some_and(|a| a == "-u");
    for f in all.iter().skip(back as usize).map(PathBuf::from) {
        let old = fs::read(&f).unwrap();
        let new = if back {
            let mut jpeg = vec![];
            decode_lepton(&mut Cursor::new(&old), &mut jpeg, &EnabledFeatures::compat_lepton_vector_read(), &SingleThreadPool::default()).unwrap();
            jpeg
        } else {
            // unpacks it again too, and compares
            encode_lepton_verify(&old, &EnabledFeatures::compat_lepton_vector_write(), &SingleThreadPool::default()).unwrap().0
        };
        fs::write(f.with_extension(if back { "jpg" } else { "lep" }), &new).unwrap();
        fs::remove_file(&f).unwrap();
        (before, after) = (before + old.len(), after + new.len());
    }
    println!("{before} bytes, now {after}");
}
