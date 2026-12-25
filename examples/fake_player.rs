//! Pretends to be a music app for the tests on real machines: fake_player COVER SECONDS
#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use windows::Media::{MediaPlaybackStatus, MediaPlaybackType, Playback::MediaPlayer};
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference};
    use windows::core::h;
    let a: Vec<String> = std::env::args().collect();
    let stream = InMemoryRandomAccessStream::new()?;
    let w = DataWriter::CreateDataWriter(&stream)?;
    w.WriteBytes(&std::fs::read(&a[1]).unwrap())?;
    w.StoreAsync()?.join()?;
    let player = MediaPlayer::new()?;
    player.CommandManager()?.SetIsEnabled(false)?;
    let c = player.SystemMediaTransportControls()?;
    c.SetIsEnabled(true)?;
    c.SetIsPlayEnabled(true)?;
    c.SetIsPauseEnabled(true)?;
    let d = c.DisplayUpdater()?;
    d.SetType(MediaPlaybackType::Music)?;
    d.MusicProperties()?.SetTitle(h!("Test Pressing"))?;
    d.MusicProperties()?.SetArtist(h!("Nobody"))?;
    d.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&stream)?)?;
    d.Update()?;
    c.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    std::thread::sleep(std::time::Duration::from_secs(a[2].parse().unwrap()));
    Ok(())
}

#[cfg(target_os = "macos")]
fn main() {
    use objc2_foundation::*;
    let send = |state: &str| {
        let (name, artist, state) = (NSString::from_str("Test Pressing"), NSString::from_str("Nobody"), NSString::from_str(state));
        let length = NSNumber::new_f64(210_000.0);
        let keys = [ns_string!("Name"), ns_string!("Artist"), ns_string!("Player State"), ns_string!("Duration")];
        let info = NSDictionary::<NSString, NSObject>::from_slices(&keys, &[&**name, &**artist, &**state, &***length]);
        unsafe {
            NSDistributedNotificationCenter::defaultCenter().postNotificationName_object_userInfo_deliverImmediately(
                ns_string!("com.spotify.client.PlaybackStateChanged"),
                None,
                Some(info.cast_unchecked()),
                true,
            )
        };
    };
    let a: Vec<String> = std::env::args().collect();
    send("Playing");
    std::thread::sleep(std::time::Duration::from_secs(a[2].parse().unwrap()));
    send("Paused");
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() {}
