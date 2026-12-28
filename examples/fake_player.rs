//! Pretends to be a music app for the tests on real machines: fake_player COVER SECONDS [live]
//! On Windows it prints what it is told to do, and what Windows says is playing.
#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use windows::Media::{MediaPlaybackStatus, SystemMediaTransportControlsButton, MediaPlaybackType, Playback::MediaPlayer};
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference};
    use windows::Foundation::{TimeSpan, TypedEventHandler};
    use windows::Media::{Control::GlobalSystemMediaTransportControlsSessionManager, SystemMediaTransportControlsTimelineProperties};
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
    c.ButtonPressed(&TypedEventHandler::new(|c: windows::core::Ref<windows::Media::SystemMediaTransportControls>, e: windows::core::Ref<windows::Media::SystemMediaTransportControlsButtonPressedEventArgs>| {
        let b = e.ok()?.Button()?;
        println!("button {}", b.0);
        // does as it is told, as a player would
        if let SystemMediaTransportControlsButton::Play | SystemMediaTransportControlsButton::Pause = b {
            c.ok()?.SetPlaybackStatus(if b == SystemMediaTransportControlsButton::Play { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused })?;
        }
        Ok(())
    }))?;
    c.PlaybackPositionChangeRequested(&TypedEventHandler::new(|_, e: windows::core::Ref<windows::Media::PlaybackPositionChangeRequestedEventArgs>| {
        println!("seek {}", e.ok()?.RequestedPlaybackPosition()?.duration / 10_000_000);
        Ok(())
    }))?;
    let d = c.DisplayUpdater()?;
    d.SetType(MediaPlaybackType::Music)?;
    d.MusicProperties()?.SetTitle(h!("Test Pressing"))?;
    d.MusicProperties()?.SetArtist(h!("Nobody"))?;
    d.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&stream)?)?;
    d.Update()?;
    c.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    let t = SystemMediaTransportControlsTimelineProperties::new()?;
    // a live stream in a browser never ends
    let end = TimeSpan { duration: if a.len() > 3 { i64::MAX } else { 200 * 10_000_000 } };
    t.SetEndTime(end)?;
    t.SetMaxSeekTime(end)?;
    c.UpdateTimelineProperties(&t)?;
    std::thread::sleep(std::time::Duration::from_secs(3));
    let all = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?;
    for s in all.GetSessions()? {
        let p = s.TryGetMediaPropertiesAsync()?.join();
        println!("session {:?} title {:?} current {}", s.SourceAppUserModelId()?, p.and_then(|p| p.Title()), all.GetCurrentSession().is_ok());
    }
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
