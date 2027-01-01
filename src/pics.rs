//! The baked pictures. Windows' program holds them. A Mac app holds its program twice, once for each processor, so there
//! they lie next to it in one file, Contents/Resources/pictures.tar. They are JPEGs without the third of their size that a
//! better coder can do without: examples/pack.rs packs them, and here every bit of them comes back.
use lepton_jpeg::{EnabledFeatures, SingleThreadPool, decode_lepton};
use std::{borrow::Cow, io::Cursor, sync::{Arc, Mutex}};

/// The unpacked pictures: a room, and every frame of the arm in it, so a song is unpacked once.
#[cfg(not(unix))]
mod kept {
    use super::*;
    /// Bytes to keep.
    const MOST: usize = 9 << 20;
    static ALL: Mutex<std::collections::VecDeque<(&str, Arc<Vec<u8>>)>> = Mutex::new(std::collections::VecDeque::new());

    pub fn has(name: &str) -> bool {
        get(name).is_some()
    }

    pub fn get(name: &str) -> Option<Arc<Vec<u8>>> {
        let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
        let p = all.iter().position(|p| p.0 == name).and_then(|i| all.remove(i))?;
        all.push_back(p.clone());
        Some(p.1)
    }

    pub fn put(name: &'static str, jpeg: &Arc<Vec<u8>>) {
        let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
        all.push_back((name, jpeg.clone()));
        while all.iter().map(|p| p.1.len()).sum::<usize>() > MOST {
            all.pop_front();
        }
    }
}

/// On the Mac they lie in a file without a name, which goes with the app: in memory they took it from 54 to 66 MB. Where
/// there can be no such file, each is unpacked again.
#[cfg(unix)]
mod kept {
    use super::*;
    use std::{collections::HashMap, fs::{File, OpenOptions, remove_file}, os::unix::fs::FileExt};
    /// Bytes in the file before it starts over. Eight players in a room are about 40 MB.
    const MOST: u64 = 48 << 20;
    type Kept = (Option<File>, HashMap<&'static str, (u64, usize)>, u64);
    static ALL: Mutex<Option<Kept>> = Mutex::new(None);

    fn open() -> Option<File> {
        let path = std::env::temp_dir().join(format!("tonearm-pictures-{}", std::process::id()));
        _ = remove_file(&path); // of an app that ended in between, with the same number
        let f = OpenOptions::new().read(true).write(true).create_new(true).open(&path).ok()?;
        remove_file(&path).ok()?;
        Some(f)
    }

    fn with<T>(f: impl FnOnce(&mut Kept) -> T) -> T {
        f(ALL.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| (open(), HashMap::new(), 0)))
    }

    pub fn has(name: &str) -> bool {
        with(|(_, places, _)| places.contains_key(name))
    }

    pub fn get(name: &str) -> Option<Arc<Vec<u8>>> {
        with(|(file, places, _)| {
            let &(at, len) = places.get(name)?;
            let mut b = vec![0; len];
            file.as_ref()?.read_exact_at(&mut b, at).ok()?;
            Some(Arc::new(b))
        })
    }

    pub fn put(name: &'static str, jpeg: &Arc<Vec<u8>>) {
        with(|(file, places, end)| {
            if *end + jpeg.len() as u64 > MOST {
                (*places, *end) = (HashMap::new(), 0);
            }
            if file.as_ref().is_some_and(|f| f.write_all_at(jpeg, *end).is_ok()) {
                places.insert(name, (*end, jpeg.len()));
                *end += jpeg.len() as u64;
            }
        })
    }
}

#[derive(Clone, Copy)]
pub struct Pic {
    pub name: &'static str,
    #[cfg(not(target_os = "macos"))]
    pub data: &'static [u8],
}

#[macro_export]
macro_rules! pic {
    ($f:literal) => {
        $crate::pics::Pic {
            name: $f,
            #[cfg(not(target_os = "macos"))]
            data: include_bytes!(concat!("../assets/", $f)),
        }
    };
}

impl Pic {
    /// The JPEG.
    pub fn jpeg(&self) -> Arc<Vec<u8>> {
        if let Some(known) = kept::get(self.name) {
            return known;
        }
        let mut jpeg = vec![];
        decode_lepton(&mut Cursor::new(self.read()), &mut jpeg, &EnabledFeatures::compat_lepton_vector_read(), &SingleThreadPool::default()).expect("baked asset");
        jpeg.shrink_to_fit(); // it grew by doubling
        let jpeg = Arc::new(jpeg);
        kept::put(self.name, &jpeg);
        jpeg
    }

    #[cfg(not(target_os = "macos"))]
    fn read(&self) -> Cow<'static, [u8]> {
        Cow::Borrowed(self.data)
    }

    #[cfg(target_os = "macos")]
    fn read(&self) -> Cow<'static, [u8]> {
        use std::{collections::HashMap, fs::File, os::unix::fs::FileExt, sync::OnceLock};
        type Tar = (File, HashMap<String, (u64, usize)>);
        // kept open, so an update that replaces the app under it does no harm
        static TAR: OnceLock<Option<Tar>> = OnceLock::new();
        let tar = TAR.get_or_init(|| {
            let f = File::open(std::env::current_exe().ok()?.parent()?.parent()?.join("Resources/pictures.tar")).ok()?;
            let places = index(|b, at| f.read_exact_at(b, at).is_ok());
            Some((f, places))
        });
        Cow::Owned(match tar {
            Some((f, places)) => {
                let (at, len) = places[self.name];
                let mut b = vec![0; len];
                f.read_exact_at(&mut b, at).expect("baked asset");
                b
            }
            // tests and examples have no app around them
            None => std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/").to_owned() + self.name).expect("baked asset"),
        })
    }
}

/// Unpacks these at the same time. The page in the browser has no threads and takes them one by one.
pub fn unpack<'a>(pics: impl Iterator<Item = &'a Pic>) {
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::scope(|s| {
        for p in pics.filter(|p| !kept::has(p.name)) {
            s.spawn(|| p.jpeg());
        }
    });
    #[cfg(target_arch = "wasm32")]
    drop(pics);
}

/// Unpacks these before they are needed, so that the arm's small steps through a song cost next to nothing.
pub fn soon(pics: &'static [Pic]) {
    #[cfg(not(target_arch = "wasm32"))]
    if pics.iter().any(|p| !kept::has(p.name)) {
        std::thread::spawn(|| pics.iter().for_each(|p| _ = p.jpeg()));
    }
}

/// Where each file of a plain tar begins, and its size.
#[cfg(any(test, target_os = "macos"))]
fn index(read: impl Fn(&mut [u8], u64) -> bool) -> std::collections::HashMap<String, (u64, usize)> {
    let (mut places, mut at, mut head) = (std::collections::HashMap::new(), 0, [0; 512]);
    while read(&mut head, at) && head[0] != 0 {
        let text = |r: std::ops::Range<usize>| String::from_utf8_lossy(&head[r]).trim_matches(['\0', ' ']).to_string();
        let len = usize::from_str_radix(&text(124..136), 8).unwrap_or(0);
        places.insert(text(0..100), (at + 512, len));
        at += 512 + len.next_multiple_of(512) as u64;
    }
    places
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn a_kept_picture_comes_back_as_it_was() {
        let p = &crate::scene::MACHINES[0].arms[0][3];
        let fresh = p.jpeg();
        assert!(super::kept::has(p.name) && super::kept::get(p.name) == Some(fresh.clone()) && fresh.starts_with(&[0xff, 0xd8]));
    }

    #[test]
    fn finds_files_in_a_tar() {
        let file = |name: &str, body: &[u8]| {
            let mut b = vec![0; 512 + body.len().next_multiple_of(512)];
            b[..name.len()].copy_from_slice(name.as_bytes());
            b[124..136].copy_from_slice(format!("{:011o}\0", body.len()).as_bytes());
            b[512..512 + body.len()].copy_from_slice(body);
            b
        };
        let tar = [file("night/a.jpg", &[7; 700]), file("bar/b.jpg", b"xyz"), vec![0; 1024]].concat();
        let at = super::index(|b, at| tar.get(at as usize..at as usize + b.len()).map(|s| b.copy_from_slice(s)).is_some());
        assert_eq!((at.len(), at["night/a.jpg"].1), (2, 700));
        let (from, len) = at["bar/b.jpg"];
        assert_eq!(&tar[from as usize..][..len], b"xyz");
    }
}
