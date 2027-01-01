// The extension in a real Firefox, spoken to in its own language (WebDriver BiDi), with a stand-in for YouTube.
// node packaging/fox.mjs, with Firefox and the example `tube` built.
import { spawn } from 'child_process';
import { mkdtempSync, readFileSync } from 'fs';
import { tmpdir } from 'os';
import { join, resolve } from 'path';
const at = (p) => join(resolve(import.meta.dirname, '..'), p);
const need = (ok, what) => { console.log(ok ? 'ok  ' : 'FAIL', what); if (!ok) process.exitCode = 1; };
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

const app = spawn(at('target/release/examples/tube'), { stdio: ['pipe', 'pipe', 'inherit'] });
const said = [];
app.stdout.on('data', (d) => said.push(...String(d).split('\n').filter(Boolean)));
const last = () => said.at(-1) ?? '';
const until = async (f, ms = 8000) => { for (let t = 0; t < ms; t += 50) { if (f()) return true; await wait(50); } return false; };

const ID = 'AAAAAAAAAAA';
const site = `<!doctype html><title>Stand-in</title><div id="movie_player"><video src="/film.webm" muted></video></div><script>
  const p = document.getElementById('movie_player'), v = p.firstChild;
  p.getPlayerResponse = () => ({ playabilityStatus: { status: 'OK', playableInEmbed: true }, microformat: { playerMicroformatRenderer: { category: 'Music' } },
    videoDetails: { videoId: '${ID}', title: 'Song A', author: 'Someone', lengthSeconds: '30', thumbnail: { thumbnails: [{ url: 'https://i.ytimg.com/vi/${ID}/hqdefault.jpg' }] } } });
  Object.assign(p, { playVideo: () => v.play(), pauseVideo: () => v.pause(), seekTo: (t) => (v.currentTime = t) });
  addEventListener('load', () => v.play());
</script>`;

const fox = spawn(process.env.FIREFOX ?? 'firefox', ['--headless', '--no-remote', '--profile', mkdtempSync(join(tmpdir(), 'fox-')), '--remote-debugging-port', '9223'], { stdio: ['ignore', 'ignore', 'pipe'] });
let ready = '';
fox.stderr.on('data', (d) => (ready += d));
try {
  if (!(await until(() => ready.includes('WebDriver BiDi listening'), 40000))) throw Error(`Firefox doesn't answer: ${ready}`);
  const socket = new WebSocket('ws://127.0.0.1:9223/session'), waiting = new Map();
  let n = 0;
  const ask = (method, params = {}) => new Promise((ok, no) => { waiting.set(++n, [ok, no]); socket.send(JSON.stringify({ id: n, method, params })); });
  socket.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id) return waiting.get(m.id)[m.type === 'success' ? 0 : 1](m.result ?? Error(`${m.error}: ${m.message}`));
    const film = m.params.request.url.endsWith('/film.webm');
    ask('network.provideResponse', { request: m.params.request.request, statusCode: 200, headers: [{ name: 'content-type', value: { type: 'string', value: film ? 'video/webm' : 'text/html' } }],
      body: film ? { type: 'base64', value: readFileSync(at('tests/film.webm'), 'base64') } : { type: 'string', value: site } }).catch(() => {});
  };
  await new Promise((r) => (socket.onopen = r));
  const { capabilities } = await ask('session.new', { capabilities: {} });
  console.log(capabilities.browserName, capabilities.browserVersion);
  await ask('webExtension.install', { extensionData: { type: 'path', path: at('extension') } });
  await ask('session.subscribe', { events: ['network.beforeRequestSent'] });
  await ask('network.addIntercept', { phases: ['beforeRequestSent'], urlPatterns: [{ type: 'pattern', hostname: 'www.youtube.com' }] });
  const { context } = await ask('browsingContext.create', { type: 'tab' });
  await ask('browsingContext.navigate', { context, url: `https://www.youtube.com/watch?v=${ID}`, wait: 'complete' });
  need(await until(() => last().startsWith('Song A | Someone |  | playing=true film=true length=30')), `the app hears what plays: ${last()}`);
  app.stdin.write('toggle\n');
  need(await until(() => last().includes('playing=false')), 'pauses the tab');
  app.stdin.write('play\n');
  need(await until(() => last().includes('playing=true')), 'and plays it again');
  app.stdin.write('seek 20\n');
  need(await until(() => / at=2[01]\./.test(last())), `moves it: ${last()}`);
  await ask('browsingContext.close', { context });
  need(await until(() => last() === 'nothing'), `knows when the tab is closed: ${last()}`);
} finally {
  fox.kill();
  app.kill();
}
process.exit();
