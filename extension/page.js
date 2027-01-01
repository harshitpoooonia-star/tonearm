// Runs inside YouTube's page, next to its player. Says what plays there and does what Tonearm asks.
(() => {
  const player = () => document.getElementById('movie_player');
  let last = '';

  function state(video) {
    const p = player(), r = p?.getPlayerResponse?.(), d = r?.videoDetails;
    if (!d || !p.contains(video)) return;
    const ytm = location.hostname === 'music.youtube.com';
    if (!ytm && !d.musicVideoType && r.microformat?.playerMicroformatRenderer?.category !== 'Music') return say('');
    // the one that is in the page while an advert plays is the advert's
    const ad = p.classList.contains('ad-showing');
    const words = navigator.mediaSession?.metadata;
    const live = d.isLive || !isFinite(video.duration);
    // "Topic" channels and songs in YouTube Music only show their cover
    const still = / - Topic$/.test(d.author) || /_ATV$/.test(d.musicVideoType ?? '') || video.videoWidth === video.videoHeight;
    const film = !ad && !live && !still && r.playabilityStatus?.playableInEmbed === true;
    // the song's own cover in YouTube Music; elsewhere the page's copy of the picture has black bars
    const covers = (ytm && words?.artwork) || d.thumbnail?.thumbnails || [];
    // YouTube's 4:3 pictures have black bars
    const cover = covers.findLast((c) => c.width > c.height * 1.5) ?? covers.at(-1);
    const line = (s) => String(s ?? '').replace(/\s+/g, ' ').trim();
    say([d.videoId, +!(video.paused || video.ended), ad ? 0 : video.currentTime.toFixed(3), Date.now(), video.playbackRate, live ? 0 : Number(d.lengthSeconds) || 0, +film,
      line(cover?.src ?? cover?.url), line(words?.title || d.title), line(words?.artist || d.author), line(words?.album)].join('\n'));
  }

  function say(text) {
    if (text === last) return;
    last = text;
    document.dispatchEvent(new CustomEvent('tonearm-tab', { detail: text }));
  }

  const heard = (e) => { if (e.target instanceof HTMLVideoElement) state(e.target); };
  for (const on of ['playing', 'pause', 'seeked', 'ratechange', 'ended', 'loadedmetadata']) document.addEventListener(on, heard, true);
  // the words for a new song come a moment after its sound
  document.addEventListener('playing', (e) => setTimeout(heard, 1500, e), true);

  document.addEventListener('tonearm-do', ({ detail }) => {
    const p = player(), video = p?.querySelector('video'), [what, value] = detail.split(' ');
    if (!video) return;
    ({
      play: () => p.playVideo(),
      pause: () => p.pauseVideo(),
      toggle: () => (video.paused ? p.playVideo() : p.pauseVideo()),
      next: () => p.nextVideo(),
      previous: () => p.previousVideo(),
      seek: () => p.seekTo(Number(value), true),
      tell: () => { last = ''; state(video); },
    })[what]?.();
  });
})();
