// The extension in a real Chromium, the link in the app and the page for the sleeve, with a stand-in for YouTube:
// YouTube doesn't play for machines in a data centre. node packaging/tube.mjs, with Playwright and the example `tube` built.
import { createRequire } from 'module';
import { spawn } from 'child_process';
import { mkdtempSync, readFileSync } from 'fs';
import { tmpdir } from 'os';
import { join, resolve } from 'path';
const { chromium } = createRequire(join(process.env.NODE_PATH ?? process.cwd(), 'x'))('playwright');
const root = resolve(import.meta.dirname, '..'), at = (p) => join(root, p);
const need = (ok, what) => { console.log(ok ? 'ok  ' : 'FAIL', what); if (!ok) process.exitCode = 1; };
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

const app = spawn(at('target/release/examples/tube'), { stdio: ['pipe', 'pipe', 'inherit'] });
let said = [];
app.stdout.on('data', (d) => said.push(...String(d).split('\n').filter(Boolean)));
const last = () => said.at(-1) ?? '';
const until = async (f, ms = 4000) => { for (let t = 0; t < ms; t += 50) { if (f()) return true; await wait(50); } return false; };

const ID = 'AAAAAAAAAAA', OTHER = 'BBBBBBBBBBB';
// what the extension reads from YouTube's page
const site = `<!doctype html><title>Stand-in</title><div id="movie_player"><video src="/film.webm" muted></video></div><script>
  const p = document.getElementById('movie_player'), v = p.firstChild, q = new URLSearchParams(location.search);
  let id = q.get('v'); const list = ['${ID}', '${OTHER}'];
  p.getPlayerResponse = () => ({ playabilityStatus: { status: 'OK', playableInEmbed: q.get('embed') !== '0' }, microformat: { playerMicroformatRenderer: { category: q.get('category') ?? 'Music' } },
    videoDetails: { videoId: id, title: 'Song ' + id[0], author: q.get('author') ?? 'Someone', lengthSeconds: '30', thumbnail: { thumbnails: [{ url: 'https://i.ytimg.com/vi/' + id + '/hqdefault.jpg' }] } } });
  Object.assign(p, { playVideo: () => v.play(), pauseVideo: () => v.pause(), seekTo: (t) => (v.currentTime = t), nextVideo: () => go(1), previousVideo: () => go(-1) });
  function go(n) { id = list[(list.indexOf(id) + n + 2) % 2]; v.load(); v.play(); }
  addEventListener('load', () => v.play());
</script>`;
// YouTube's player, as far as the page for the sleeve knows it
const api = `window.YT = { Player: class {
  constructor(id, o) { const v = this.v = document.createElement('video'); v.id = id; v.src = '/film.webm'; v.muted = true; v.style.cssText = 'background:#000;object-fit:contain'; document.getElementById(id).replaceWith(v); this.setSize(o.width, o.height); setTimeout(() => o.events.onReady({ target: this }), 300); }
  setSize(w, h) { this.v.style.width = w + 'px'; this.v.style.height = h + 'px'; } mute() { this.v.muted = true; }
  loadVideoById(id, t) { this.id = id; this.v.currentTime = t; this.v.play(); } playVideo() { this.v.play(); } pauseVideo() { this.v.pause(); }
  seekTo(t) { this.v.currentTime = t; } getCurrentTime() { return this.v.currentTime; } setPlaybackRate(r) { this.v.playbackRate = r; } getPlayerState() { return this.v.paused ? 2 : 1; }
} }; onYouTubeIframeAPIReady();`;

const browser = await chromium.launchPersistentContext(mkdtempSync(join(tmpdir(), 'tube-')), {
  channel: 'chromium', headless: true, viewport: { width: 360, height: 360 },
  args: [`--disable-extensions-except=${at('extension')}`, `--load-extension=${at('extension')}`],
});
await browser.route('**/*', (r) => {
  const u = new URL(r.request().url());
  if (u.pathname === '/film.webm') return r.fulfill({ path: at('tests/film.webm'), headers: { 'accept-ranges': 'bytes' } });
  if (u.pathname === '/iframe_api') return r.fulfill({ contentType: 'text/javascript', body: api });
  if (u.hostname === 'app.tonearm.desktop') return r.fulfill({ contentType: 'text/html', body: readFileSync(at('src/film.html'), 'utf8') });
  if (u.hostname.endsWith('youtube.com')) return r.fulfill({ contentType: 'text/html', body: site });
  return u.hostname === '127.0.0.1' ? r.continue() : r.abort();
});
try {
  await until(() => said.length);
  const tab = await browser.newPage();
  await tab.goto(`https://www.youtube.com/watch?v=${ID}`);
  need(await until(() => last().startsWith('Song A | Someone |  | playing=true film=true length=30')), `the app hears what plays: ${last()}`);

  // the page for the sleeve, in time with the tab
  const sleeve = await browser.newPage();
  await sleeve.goto('https://app.tonearm.desktop/');
  await sleeve.evaluate(`place([[2,40],[312,3],[335,310],[34,342]]); ${last().split(' | ').at(-1)}`);
  await wait(4000);
  const now = (p) => p.evaluate(() => [document.querySelector('video').currentTime, Date.now() / 1000, document.querySelector('video').paused]);
  const apart = async () => { const [a, b] = [await now(tab), await now(sleeve)]; return Math.abs((a[0] - a[1]) - (b[0] - b[1])); };
  let off = await apart();
  need(off < 0.15, `the film keeps to the tab's time, ${off.toFixed(3)} s apart`);
  await sleeve.screenshot({ path: process.env.SHOT ?? join(tmpdir(), 'tube.png') });

  // orders, to a tab that nobody looks at
  const count = said.length;
  app.stdin.write('toggle\n');
  need(await until(() => last().includes('playing=false')), 'pauses the tab');
  app.stdin.write('play\n');
  need(await until(() => last().includes('playing=true')), 'and plays it again');
  app.stdin.write('seek 20\n');
  need(await until(() => / at=2[01]\./.test(last())), `moves it: ${last()}`);
  await sleeve.evaluate(last().split(' | ').at(-1));
  await wait(3000);
  off = await apart();
  need(off < 0.15, `and the film follows, ${off.toFixed(3)} s apart`);
  app.stdin.write('next\n');
  need(await until(() => last().startsWith('Song B')), 'goes on to the next song');
  await wait(1700);
  need(said.length - count < 14, `says only what is new (${said.length - count} times)`);

  for (const [what, query, want] of [['no video without permission', 'embed=0', 'film=false'], ['a cover is no video', 'author=Someone%20-%20Topic', 'film=false']]) {
    await tab.goto(`https://www.youtube.com/watch?v=${ID}&${query}`);
    need(await until(() => last().startsWith('Song A') && last().includes(want)), what);
  }
  await tab.goto(`https://www.youtube.com/watch?v=${ID}&category=Gaming`);
  need(await until(() => last() === 'nothing'), 'says nothing about other videos');
  await tab.goto(`https://www.youtube.com/watch?v=${ID}`);
  await until(() => last().startsWith('Song A'));
  app.stdin.write('show\n');
  await wait(500);
  await tab.close();
  need(await until(() => last() === 'nothing', 8000), 'knows when the tab is closed');
} finally {
  await browser.close();
  app.kill();
}
