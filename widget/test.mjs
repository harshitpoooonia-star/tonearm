// node widget/test.mjs: what the widget makes of a song, with the web's answers written out here
import { readFileSync } from "node:fs";
import assert from "node:assert";
const code = readFileSync(new URL("widget.js", import.meta.url), "utf8");
const { widget, lightOf, linesOf, pageOf, inTime } = new Function("fetch", "let widget;" + code + ";return { widget, lightOf, linesOf, pageOf, inTime }")((...a) => answer(...a));
let answer;
const reply = (body, status = 200) => ({ ok: status < 400, status, json: async () => body, text: async () => body });
const listens = (...songs) => reply({ payload: { listens: songs.map(track_metadata => ({ track_metadata })) } });
const load = async (state, name = "someone") => { const ctx = { state, now: 1e12, settings: { title: "", name } }; await widget.load(ctx); return ctx.state.song; };

assert.equal(lightOf(["090d0e", "cde0f2", "8fb4d8"]), "blue");
assert.equal(lightOf(["b01020", "ffffff"]), "red");
assert.equal(lightOf(["101010", "eeeeee"]), "grey");

const song = { track_name: "Get Lucky (Radio Edit)", artist_name: "Daft Punk feat. Pharrell", additional_info: { duration_ms: 240000 } };
answer = async url => url.endsWith("playing-now") ? listens(song) : url.includes("itunes") ? reply({ results: [
  { trackName: "Get Lucky", artistName: "Some Tribute Band", artworkUrl100: "https://is1-ssl.mzstatic.com/wrong/100x100bb.jpg" },
  { trackName: "Get Lucky", artistName: "Daft Punk", artworkUrl100: "https://is4-ssl.mzstatic.com/right/100x100bb.jpg", trackViewUrl: "https://music.apple.com/x" }] }) : reply('{"bgColor":"b01020","textColor1":"ffffff"}');
let got = await load({});
assert.equal(got.cover, "https://is1-ssl.mzstatic.com/right/600x600bb.jpg");
assert.equal(got.light, "red");
assert.equal(got.until, 1e12 + 240000);

// nothing plays: the last song, which is over
answer = async url => url.endsWith("playing-now") ? listens() : url.includes("listens?") ? listens(song) : reply("", 503);
got = await load({});
assert.deepEqual([got.title, got.until, got.cover], [song.track_name, 0, ""]);

answer = async () => reply("", 404);
assert.deepEqual(await load({}), { missing: true });
answer = async () => listens();
assert.deepEqual(await load({}), { empty: true });
answer = async () => reply("", 500);
await assert.rejects(load({ song: { title: "kept" } }));
answer = () => assert.fail("no name, so nothing is asked");
assert.equal(await load({ song: { title: "old" } }, " "), null);

// lyrics: stamps, repeats, a gap that ends a line, and words without times
assert.deepEqual(linesOf({ syncedLyrics: "[ar:x]\n[00:10.50] one\n[00:20][01:00.00]again\n[00:30.00]\n" }, 90), [[10.5, 20, "one"], [20, 30, "again"], [60, 90, "again"]]);
assert.deepEqual(linesOf({ syncedLyrics: null, plainLyrics: "a\n\nb" }, 90), [[null, null, "a"], [null, null, "b"]]);
assert.deepEqual(linesOf(null, 90), []);

// the lines keep time only from a tap, only while that song is on, and turn their pages by themselves
const lrc = Array.from({ length: 20 }, (_, i) => `[00:${String(10 + i * 2).padStart(2, "0")}.00]line ${i}`).join("\n");
let playing = song;
answer = async url => url.endsWith("playing-now") ? (playing ? listens(playing) : listens()) : url.includes("listens?") ? listens(song) : url.includes("lrclib") ? reply({ duration: 240, syncedLyrics: lrc }) : reply("", 503);
const ctx = { state: structuredClone(widget.initialState), now: 1e12, family: "large", width: 342, height: 358, locale: "en", timeZone: "UTC", settings: { title: "", name: "someone" } }, g = () => ctx.state.song;
await widget.load(ctx); widget.actions.words(ctx);
assert.equal(inTime(ctx, g()), false);
ctx.now += 5000; widget.actions.sync(ctx, { at: 3 });
assert.equal(g().start, ctx.now - 16000);
assert.equal(inTime(ctx, g()), true);
assert.ok(widget.timeline(ctx).some(e => e.at === g().start + 20000), "the page turns with its sixth line");
ctx.now += 5000; assert.equal(pageOf(ctx, g()), 1);
await widget.load(ctx); assert.equal(inTime(ctx, g()), true, "a new look at the same song keeps the time");
ctx.now = g().start + 240000; assert.equal(inTime(ctx, g()), false, "the song is over");
ctx.now -= 100000; playing = null; await widget.load(ctx); assert.equal(inTime(ctx, g()), false, "the player stopped");
widget.actions.sync(ctx, { at: 0 }); playing = { ...song, track_name: "Another" }; await widget.load(ctx); assert.equal(inTime(ctx, g()), false, "another song");
console.log("ok");
