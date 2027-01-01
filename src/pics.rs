//! The baked pictures. Windows' program holds them. A Mac app holds its program twice, once for each processor, so there
//! they lie next to it in one file, Contents/Resources/pictures.tar. They are JPEGs without the third of their size that a
//! better coder can do without: examples/pack.rs packs them, and here every bit of them comes back.
use lepton_jpeg::{EnabledFeatures, SingleThreadPool, decode_lepton};
use std::{borrow::Cow, collections::VecDeque, io::Cursor, sync::{Arc, Mutex}};

/// Bytes of unpacked pictures to keep: a room, and every frame of the arm in it, so a song is unpacked once.
const KEPT: usize = 9 << 20;
static UNPACKED: Mutex<VecDeque<(&str, Arc<Vec<u8>>)>> = Mutex::new(VecDeque::new());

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
        if let Some(known) = self.known() {
            return known;
        }
        let mut jpeg = vec![];
        decode_lepton(&mut Cursor::new(self.read()), &mut jpeg, &EnabledFeatures::compat_lepton_vector_read(), &SingleThreadPool::default()).expect("baked asset");
        jpeg.shrink_to_fit(); // it grew by doubling
        let jpeg = Arc::new(jpeg);
        let mut all = UNPACKED.lock().unwrap_or_else(|e| e.into_inner());
        all.push_back((self.name, jpeg.clone()));
        while all.iter().map(|p| p.1.len()).sum::<usize>() > KEPT {
            all.pop_front();
        }
        jpeg
    }

    fn known(&self) -> Option<Arc<Vec<u8>>> {
        let mut all = UNPACKED.lock().unwrap_or_else(|e| e.into_inner());
        let p = all.iter().position(|p| p.0 == self.name).and_then(|i| all.remove(i))?;
        all.push_back(p.clone());
        Some(p.1)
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
        for p in pics.filter(|p| p.known().is_none()) {
            s.spawn(|| p.jpeg());
        }
    });
    #[cfg(target_arch = "wasm32")]
    drop(pics);
}

/// Unpacks these before they are needed, so that the arm's small steps through a song cost next to nothing.
pub fn soon(pics: &'static [Pic]) {
    #[cfg(not(target_arch = "wasm32"))]
    if pics.iter().any(|p| p.known().is_none()) {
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
