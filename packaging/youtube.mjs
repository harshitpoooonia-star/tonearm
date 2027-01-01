// A stand-in for YouTube's player, which doesn't play for machines in a data centre: as much of it as src/film.html knows.
// node packaging/youtube.mjs CERTIFICATE KEY, or a .pfx file alone, serves it as https://www.youtube.com for the real app.
import { createServer } from 'https';
import { readFileSync } from 'fs';
import { join, resolve } from 'path';

export const api = `window.YT = { Player: class {
  constructor(id, o) { this.o = o; const v = this.v = document.createElement('video'); v.id = id; v.src = new URL('/film.webm', document.querySelector('script[src*=iframe_api]').src); v.muted = true; v.playsInline = true; v.style.cssText = 'background:#000;object-fit:contain'; document.getElementById(id).replaceWith(v); this.setSize(o.width, o.height); setTimeout(() => o.events.onReady({ target: this }), 300); }
  setSize(w, h) { this.v.style.width = w + 'px'; this.v.style.height = h + 'px'; } mute() { this.v.muted = true; }
  loadVideoById(id, t) { if (id.startsWith('blocked')) return setTimeout(() => this.o.events.onError({ data: 150 }), 200); this.v.currentTime = t; this.v.play(); } playVideo() { this.v.play(); } pauseVideo() { this.v.pause(); }
  seekTo(t) { this.v.currentTime = t; } getCurrentTime() { return this.v.currentTime; } setPlaybackRate(r) { this.v.playbackRate = r; } getPlayerState() { return this.v.ended ? 1 : this.v.paused ? 2 : this.v.readyState < 3 ? 3 : 1; }
} }; onYouTubeIframeAPIReady();`;

const [cert, key] = process.argv.slice(2);
if (resolve(process.argv[1]) === import.meta.filename) {
  const film = readFileSync(join(import.meta.dirname, '../tests/film.webm'));
  createServer(key ? { cert: readFileSync(cert), key: readFileSync(key) } : { pfx: readFileSync(cert), passphrase: 'tube' }, (q, s) => {
    console.log(q.method, q.url, q.headers.referer ?? '-', q.headers.range ?? '');
    if (q.url !== '/film.webm') return s.writeHead(q.url === '/iframe_api' ? 200 : 404, { 'content-type': 'text/javascript', 'cache-control': 'no-store' }).end(q.url === '/iframe_api' ? api : '');
    const [from, to] = (/bytes=(\d+)-(\d*)/.exec(q.headers.range ?? '') ?? [0, 0, '']).slice(1).map((n, i) => (n === '' ? film.length - 1 : Number(n)));
    const head = { 'content-type': 'video/webm', 'accept-ranges': 'bytes', 'cache-control': 'no-store', 'content-length': to - from + 1 };
    s.writeHead(q.headers.range ? 206 : 200, q.headers.range ? { ...head, 'content-range': `bytes ${from}-${to}/${film.length}` } : head).end(film.subarray(from, to + 1));
  })
  // on every address Windows would ask about its firewall, and on one macOS would want root
  .listen(443, process.platform === 'win32' ? '127.0.0.1' : undefined, () => console.log('open'));
}
