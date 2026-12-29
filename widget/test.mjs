// node widget/test.mjs: what the widget makes of a song, with the web's answers written out here
import { readFileSync } from "node:fs";
import assert from "node:assert";
const code = readFileSync(new URL("widget.js", import.meta.url), "utf8");
const { widget, lightOf } = new Function("fetch", "let widget;" + code + ";return { widget, lightOf }")((...a) => answer(...a));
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
console.log("ok");
