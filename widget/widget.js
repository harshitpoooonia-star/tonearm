// Tonearm on the iPhone's Home Screen. The rooms are Tonearm's own pictures, baked by pictures.py; the arm crosses the record over one side of 22 minutes.
const PICTURES = "https://raw.githubusercontent.com/harshitpoooonia-star/tonearm/8298f495c58104d9f5da9b0634abdbdc05447c39/widget/pictures/";
const FULL = { maxWidth: "infinity", maxHeight: "infinity" };
const box = (x, y, w, h, ...kids) => ZStack({ align: "topLeading", width: w, height: h, frameAlign: "topLeading", offset: { x, y } }, kids);
const DAY = 86400000;
const dayAt = (year, month, day) => Date.UTC(year, month - 1, day) / DAY;
const FORMATS = new Map(), formatOf = (locale, options) => { const key = locale + JSON.stringify(options); if (!FORMATS.has(key)) FORMATS.set(key, new Intl.DateTimeFormat(locale, options)); return FORMATS.get(key); };
const dayOf = (when, zone) => {
  if (typeof when === "number" && Math.abs(when) < 1e7) return when;
  const date = new Date(when), p = {};
  for (const { type, value } of formatOf("en-US", { timeZone: zone, year: "numeric", month: "numeric", day: "numeric" }).formatToParts(date)) p[type] = +value;
  return dayAt(p.year, p.month, p.day);
};
const partsOf = day => { const d = new Date(day * DAY); return { year: d.getUTCFullYear(), month: d.getUTCMonth() + 1, n: d.getUTCDate(), weekday: d.getUTCDay() }; };
const sayDay = (day, locale, options) => formatOf(locale, { ...options, timeZone: "UTC" }).format(new Date(day * DAY));
const daysFrom = (first, n) => Array.from({ length: n }, (_, i) => first + i);
const weekOf = (day, firstWeekday = 0) => daysFrom(day - (partsOf(day).weekday - firstWeekday + 7) % 7, 7);
const count = (n, one, many = one + "s") => n + " " + (+n === 1 ? one : many);

const GROUND = "#17110D", INK = "#FFFFFF", GRAY = "#FFFFFFD9", GOLD = "#E8A84C", GLASS = "#FFFFFF33", RIM = "#FFFFFF4D";
const MIN = 60000, SIDE = 22, REST = 30 * MIN; // half an hour after a side ends, a new record waits
const ROOMS = [["My day", "sun-horizon"], ["Night", "moon"], ["Morning", "sun"], ["Listening bar", "wine"]], FILES = ["", "night", "morning", "bar"];
// name, file, then [scale, top] of the picture in medium and in small, then the arm's patch in the 2 shapes, as pictures.py prints it
const PLAYERS = [
  ["Classic", "classic", [0.66, 212], [0.474, 214]],
  ["Horn", "horn", [0.45, 44], [0.474, 40]],
  ["Glass", "glass", [0.66, 212], [0.474, 214]],
  ["Upright", "upright", [0.56, 108], [0.474, 108]],
  ["Club", "club", [0.66, 212], [0.474, 214]],
  ["Suitcase", "suitcase", [0.46, 66], [0.474, 70]],
];
const ARMS = {
  tall: [[87, 240, 234, 155], [151, 195, 191, 190], [141, 220, 190, 116], [156, 181, 136, 170], [117, 230, 190, 150], [117, 230, 190, 126]],
  wide: [[199, 141, 140, 93], [237, 115, 105, 114], [223, 129, 113, 70], [240, 106, 82, 102], [217, 135, 113, 91], [217, 135, 113, 76]],
};
const settingsOf = ctx => ctx.settings ?? Object.fromEntries(Object.entries(widget.settings).map(([key, s]) => [key, s.default]));

const now = ctx => {
  const s = ctx.state, on = s.end > ctx.now, over = !on && s.end > 0 && ctx.now < s.end + REST;
  const side = on || over ? s.side : s.end > 0 ? "A" : s.side;
  return { on, over, side, next: over && side === "A" ? "B" : over ? "A" : side, gone: on ? (ctx.now - s.start) / (s.end - s.start) : over ? 1 : 0 };
};
const sidesOn = (ctx, day) => (ctx.state.log[day] ?? 0) - (ctx.state.end > ctx.now && day === ctx.state.day ? 1 : 0); // a side counts once it is over
const lookOf = ctx => ({ player: ctx.state.player ?? 0, room: ctx.state.room ?? 0, dark: ctx.state.dark ?? false });
const hourOf = ctx => new Date(ctx.now).getHours();
const songOf = ctx => { const g = settingsOf(ctx).name.trim() ? ctx.state.song : null; return g?.title ? { ...g, live: g.until > ctx.now } : null; };

// ---- what is playing: ListenBrainz knows it from Spotify and from Apple Music. The cover and its colours are Apple's.
const LIGHTS = [["red", 0], ["gold", 0.11], ["green", 0.38], ["blue", 0.6], ["violet", 0.82]];
/** The album light nearest to the strongest of the cover's colours, given as hex. */
const lightOf = colors => {
  const best = colors.map((hex, i) => {
    const [r, g, b] = [0, 2, 4].map(k => parseInt(hex.slice(k, k + 2), 16) / 255), top = Math.max(r, g, b), c = top - Math.min(r, g, b);
    const hue = !c ? 0 : (top === r ? (g - b) / c + 6 : top === g ? (b - r) / c + 2 : (r - g) / c + 4) / 6 % 1;
    return { hue, c: i ? c : c * 1.5 }; // the first is the ground of the cover
  }).sort((a, b) => b.c - a.c)[0];
  if (!best || best.c < 0.12) return "grey";
  const far = h => Math.min(Math.abs(h - best.hue), 1 - Math.abs(h - best.hue));
  return LIGHTS.slice().sort((a, b) => far(a[1]) - far(b[1]))[0][0];
};
const plain = s => String(s ?? "").toLowerCase().replace(/\s*[([].*$|\s+-\s.*$/, "").trim();
/** The search result with this title by this artist, best from the same album. A wrong cover is worse than none. */
const match = (results, g) => {
  const by = s => plain(s).split(/\s*(?:,|&| feat\.? | ft\.? | and | x )\s*/)[0];
  const hits = (Array.isArray(results) ? results : []).filter(r => plain(r.trackName) === plain(g.title) && by(r.artistName) === by(g.artist));
  return hits.find(r => plain(r.collectionName) === plain(g.album)) ?? hits[0];
};
const get = async (what, url) => { const r = await fetch(url); if (!r.ok) throw new Error("HTTP " + r.status + " for " + what); return r; };

const t = (s, font, weight, o = {}) => Text(String(s), { font, weight, color: INK, lineLimit: 1, ...o });
const t15 = (s, o = {}) => t(s, 15, "regular", { color: GRAY, ...o });
const small = (s, o = {}) => t(s, 13, "regular", { color: GRAY, ...o });

/** The room with its record player, k times its size with the picture's corner at (x, y). What is larger than the widget is laid out within it and scaled up, so that it moves nothing else. */
const room = (ctx, shape, x, y, full) => {
  const { player, room: r, dark } = lookOf(ctx), n = now(ctx), g = songOf(ctx), h = hourOf(ctx);
  const file = [shape, FILES[r] || (h >= 6 && h < 18 ? "morning" : "night"), PLAYERS[player][1], dark ? "off" : "on", g ? g.light : "sun"].join("-");
  const place = n.on ? Math.min(2, Math.floor(n.gone * 3)) : !n.over && g?.live ? 1 : null;
  const [ax, ay, aw, ah] = ARMS[shape][player], tall = shape === "tall" ? 554 : 358;
  const up = Math.max(1, full * tall / ctx.height, full * 342 / ctx.width), k = full / up, width = 342 * k, height = tall * k;
  const picture = (name, w, height, o) => Image(PICTURES + name + ".jpg", { mode: "fill", media: true, width: w, height, ...o });
  return ZStack({ align: "topLeading", width, height, scale: up, offset: { x: x + width * (up - 1) / 2, y: y + height * (up - 1) / 2 } },
    box(0, 0, width, height, picture(file, width, height, { label: ROOMS[r][0] + ", " + PLAYERS[player][0] + " record player" })),
    place === null ? null : box(ax * k, ay * k, aw * k, ah * k, picture(file + "-" + place, aw * k, ah * k, { label: "The needle is on the record" })),
    // the sleeve in the room, which leans back by 5 degrees
    shape === "wide" && g?.cover ? box(12.4 * k, 72 * k, 121 * k, 119 * k, Image(g.cover, { mode: "fill", media: true, width: 121 * k, height: 119 * k, rotation: -5, privacy: true, label: "Album cover" })) : null);
};
const shade = (x, y, w, h, from, to, stops) => box(x, y, w, h, Rectangle({ width: w, height: h, fill: { linear: stops, from, to } }));

widget = {
  layout: 2,
  settings: {
    title: { title: "Title", type: "text", default: "" },
    name: { title: "Name", type: "text", default: "", reload: true },
  },
  perSettings: ["song"],
  initialState: { side: "A", start: 0, end: 0, day: 0, log: {}, player: 0, room: 0, dark: false, song: null },
  refreshMinutes: 15,
  async load(ctx) {
    const name = settingsOf(ctx).name.trim(), old = ctx.state.song;
    if (!name) { ctx.state.song = null; return; }
    const user = "https://api.listenbrainz.org/1/user/" + encodeURIComponent(name) + "/";
    const first = async path => {
      const r = await fetch(user + path);
      if (r.status === 404) return undefined;
      if (!r.ok) throw new Error("HTTP " + r.status + " for listens");
      const list = (await r.json())?.payload?.listens;
      if (!Array.isArray(list)) throw new Error("listens have another shape");
      return list[0] ?? null;
    };
    const live = await first("playing-now"), heard = live === null ? await first("listens?count=1") : live;
    if (heard === undefined) { ctx.state.song = { missing: true }; return; }
    const m = heard?.track_metadata;
    if (!m?.track_name) { ctx.state.song = { empty: true }; return; }
    const g = { title: String(m.track_name).slice(0, 120), artist: String(m.artist_name ?? "").slice(0, 120), album: String(m.release_name ?? "").slice(0, 120), light: "grey", cover: "", url: "", at: ctx.now };
    const same = old?.title === g.title && old?.artist === g.artist, info = m.additional_info ?? {};
    // a song that is still on when the widget looks again keeps its end; at the end it counts as played
    g.until = !live ? 0 : same && old.until > ctx.now ? old.until : ctx.now + Math.min(20 * MIN, Number(info.duration_ms) || 4 * MIN);
    if (same && old.cover) Object.assign(g, { light: old.light, cover: old.cover, url: old.url });
    else try {
      const found = match((await (await get("the cover", "https://itunes.apple.com/search?entity=song&limit=25&term=" + encodeURIComponent(g.artist + " " + g.title))).json())?.results, g);
      if (found) {
        g.cover = String(found.artworkUrl100 ?? "").replace(/^https:\/\/is\d-ssl\./, "https://is1-ssl.").replace("100x100bb", "600x600bb");
        if (!g.cover.startsWith("https://is1-ssl.mzstatic.com/")) g.cover = "";
        const page = String(found.trackViewUrl ?? "");
        if (page.startsWith("https://music.apple.com/")) {
          g.url = page;
          const colors = (await (await get("the colours", page)).text()).match(/"bgColor":"[0-9a-f]{6}"[^{}]{0,400}/)?.[0].match(/(?<=olor\d?":")[0-9a-f]{6}/g);
          g.light = lightOf(colors ?? []);
        }
      }
    } catch (e) { console.log(e.message); } // the song shows without its cover, and the next look tries again
    if (/spotify/i.test([info.music_service, info.listening_from, info.submission_client, info.origin_url].join(" "))) g.url = /^https:\/\/open\.spotify\.com\//.test(info.origin_url) ? info.origin_url : "https://open.spotify.com/search/" + encodeURIComponent(g.artist + " " + g.title);
    ctx.state.song = g;
  },
  actions: {
    drop(ctx) {
      const s = ctx.state, n = now(ctx);
      if (n.on) return;
      s.side = n.next; s.start = ctx.now; s.end = ctx.now + SIDE * MIN; s.day = dayOf(ctx.now, ctx.timeZone);
      s.log = Object.fromEntries(Object.entries(s.log).filter(([day]) => +day > s.day - 60));
      s.log[s.day] = (s.log[s.day] ?? 0) + 1;
    },
    lift(ctx) {
      const s = ctx.state;
      if (s.end <= ctx.now) return;
      s.log[s.day] -= 1; s.end = 0;
    },
    async toggle(ctx) { return now(ctx).on ? widget.actions.lift(ctx) : widget.actions.drop(ctx); },
    player(ctx, args) { ctx.state.player = args?.to ?? (lookOf(ctx).player + 1) % PLAYERS.length; },
    room(ctx, args) { ctx.state.room = args?.to ?? (lookOf(ctx).room + 1) % ROOMS.length; },
    lamp(ctx) { ctx.state.dark = !lookOf(ctx).dark; },
    async refresh(ctx) { return widget.load(ctx); },
  },
  timeline(ctx) {
    const s = ctx.state, on = s.end > ctx.now, third = (s.end - s.start) / 3, at = on ? [1, 2, 3].map(i => s.start + i * third) : [];
    const turns = [0, 1, 2].flatMap(d => [0, 6, 18].map(h => { const x = new Date(ctx.now); return new Date(x.getFullYear(), x.getMonth(), x.getDate() + d, h).getTime() + 1000; }));
    return [...at, s.end + REST, s.song?.until ?? 0, ...turns].filter(x => x > ctx.now).sort((a, b) => a - b).map(x => ({ at: x, state: {} }));
  },
  relevantNow(ctx) { const n = now(ctx); return n.on || n.over || !!songOf(ctx)?.live; },
  render(ctx) {
    const f = ctx.family, w = ctx.width, h = ctx.height, n = now(ctx), s = ctx.state, { title, name } = settingsOf(ctx), g = songOf(ctx), { player, room: r, dark } = lookOf(ctx);
    const root = kids => ZStack({ align: "topLeading", frameAlign: "topLeading", fullBleed: true, padding: 0, containerBackground: GROUND, tint: GOLD, color: INK, lineGap: 3, ...FULL }, kids);
    const clock = (font, o = {}) => n.on ? Text({ timerInterval: [s.start, s.end], countsDown: true, monospacedDigit: true, font, weight: "bold", color: INK, lineLimit: 1, maxWidth: "infinity", frameAlign: "leading", accentable: true, ...o })
      : t(n.over ? (n.side === "A" ? "Flip it" : "The end") : SIDE + " min", font, "bold", { maxWidth: "infinity", frameAlign: "leading", accentable: true, ...o });
    const time = (font, width) => VStack({ align: "leading", spacing: 0, width }, t("Side " + n.side, 15, "semibold", { height: 19 }), clock(font, { height: font * 1.2 }));
    const word = n.on ? "Lift the needle" : "Play side " + n.next, act = { action: n.on ? "lift" : "drop", label: word };
    const main = (o, text) => Button(act, HStack({ spacing: 6, height: 40, background: INK, clip: "capsule", ...o }, Icon(n.on ? "stop" : "play", { font: 17, style: "fill", color: GROUND }), text ? t(text, 15, "semibold", { color: GROUND, padding: { trailing: 4 } }) : null));
    const round = (action, icon, label, on, size = 40) => Button({ action, label }, ZStack({ width: size, height: size, background: on ? INK : GLASS, clip: "circle", border: { color: RIM, width: 1 } }, Icon(icon, { font: 17, style: "fill", color: on ? GROUND : INK })));
    const three = [round("player", "vinyl-record", "Record player: " + PLAYERS[player][0]), round("room", ROOMS[r][1], "Room: " + ROOMS[r][0]), round("lamp", "lamp", dark ? "Lamp off" : "Lamp on", !dark)];
    const controls = HStack({ spacing: 8, height: 40, maxWidth: "infinity" }, main({ maxWidth: "infinity" }, word), three);
    const refresh = Button({ action: "refresh", label: "Look again" }, ZStack({ width: 32, height: 32, background: "#4A423CCC", clip: "circle" }, Icon("arrow-clockwise", { font: 17, color: INK })));

    // what plays, or the way to the music
    const open = (label, url) => Link(url, HStack({ height: 36, padding: { horizontal: 12 }, background: GLASS, border: { color: RIM, width: 1 }, clip: "capsule" }, t(label, 15, "semibold")));
    const line = (a, b) => VStack({ align: "leading", spacing: 6, maxWidth: "infinity", frameAlign: "leading" }, a, b);
    const art = size => g?.cover ? Image(g.cover, { mode: "fill", media: true, width: size, height: size, cornerRadius: 8, privacy: true, label: "Album cover" }) : ZStack({ width: size, height: size, background: GLASS, cornerRadius: 8 }, Icon("music-note", { font: 20, style: "fill", label: "No cover" }));
    const songLine = line(g ? t(g.title, 17, "semibold", { privacy: true, maxWidth: "infinity", frameAlign: "leading" }) : null, HStack({ spacing: 4, maxWidth: "infinity", frameAlign: "leading" }, t15(g?.live ? "Playing:" : "Last played:"), t15(g?.artist ?? "", { privacy: true, maxWidth: "infinity", frameAlign: "leading" })));
    const playing = pic => g ? Link(g.url || "https://music.apple.com/search?term=" + encodeURIComponent(g.artist + " " + g.title), HStack({ spacing: 12, height: 44, maxWidth: "infinity", padding: { leading: 4 } }, pic ? art(44) : null, songLine))
      : HStack({ spacing: 8, height: 44, maxWidth: "infinity", padding: { leading: 4 } },
        line(t(title || PLAYERS[player][0], 17, "semibold", { maxWidth: "infinity", frameAlign: "leading" }), t15(name.trim() ? (s.song?.missing ? "Name not found" : "No song yet") : ROOMS[r][0], { maxWidth: "infinity", frameAlign: "leading" })),
        open("Spotify", "https://open.spotify.com/collection"), open("Music", "https://music.apple.com/library"));
    const top = (width, height, corner = width, font = 34) => [shade(0, 0, width, height, "top", "bottom", ["#17110D99", "#17110D00"]), box(20, 16, 140, 64, time(font, 140)), name.trim() ? box(corner - 48, 16, 32, 32, refresh) : null];

    if (f === "small") {
      const [k, y] = PLAYERS[player][3], z = Math.max(w, h) / 162 * k;
      return root([room(ctx, "tall", (w - 342 * z) / 2, -y * z, z), shade(0, h - 92, w, 92, "top", "bottom", ["#17110D00", "#17110DE6"]),
        box(16, h - 58, w - 32, 44, HStack({ spacing: 8, width: w - 32, height: 44 }, VStack({ align: "leading", spacing: 0, maxWidth: "infinity", padding: { leading: 4 } }, t("Side " + n.side, 15, "regular", { height: 19, maxWidth: "infinity", frameAlign: "leading" }), clock(20, { height: 24, minScale: 0.7 })), main({ width: 40 })))]);
    }
    if (f === "medium") {
      const [k, y] = PLAYERS[player][2], z = h / 162 * k, wide = 342 * z;
      return root([box(0, 0, w, h, Rectangle({ width: w, height: h, fill: GROUND })), room(ctx, "tall", w - wide, -y * z, z), shade(w - wide - 1, 0, 90, h, "leading", "trailing", [GROUND, "#17110D00"]),
        box(20, 20, 128, 76, g && !n.on ? VStack({ align: "leading", spacing: 7, width: 128 }, t(g.title, 20, "semibold", { privacy: true, lineLimit: 2, minScale: 0.75 }), t15(g.artist, { privacy: true, lineLimit: 1 })) : VStack({ align: "leading", spacing: 4, width: 128 }, time(28, 128), t15(g?.title ?? (title || PLAYERS[player][0]), g ? { privacy: true } : {}))),
        box(16, h - 56, 88, 40, HStack({ spacing: 8 }, main({ width: 40 }), round("player", "vinyl-record", "Record player: " + PLAYERS[player][0])))]);
    }
    if (f === "extraLarge") {
      const k = Math.max(w / 342, h / 554);
      return root([room(ctx, "tall", (w - 342 * k) / 2, (h - 554 * k) / 2, k), top(w, 150), shade(0, h - 200, w, 200, "top", "bottom", ["#17110D00", "#17110DCC", "#17110DF2"]),
        box(16, h - 112, w - 32, 96, VStack({ spacing: 12, width: w - 32 }, playing(true), controls))]);
    }
    const lw = f === "extraWide" ? w / 2 : w, k = Math.max(lw / 342, h / 358);
    const large = [room(ctx, "wide", (lw - 342 * k) / 2, 0, k), top(lw, 110, w, 28), shade(0, h - 150, lw, 150, "top", "bottom", ["#17110D00", "#17110DCC", "#17110DF2"]), box(16, h - 108, lw - 32, 92, VStack({ spacing: 8, width: lw - 32 }, playing(false), controls))];
    if (f === "large") return root(large);

    const today = dayOf(ctx.now, ctx.timeZone), week = weekOf(today, 1), made = week.map(d => sidesOn(ctx, d)), sum = made.reduce((a, b) => a + b, 0), most = Math.max(3, ...made);
    const strip = VStack({ align: "leading", spacing: 8, maxWidth: "infinity" }, t(sum ? count(sum, "side") + " this week" : "This week", 15, "semibold"),
      HStack({ spacing: 0, align: "bottom" }, week.map((d, i) => VStack({ spacing: 4, maxWidth: "infinity" },
        ZStack({ align: "bottom", width: 10, height: 34 }, Capsule({ fill: made[i] || d === today ? GOLD : { color: INK, opacity: 0.25 }, width: 10, height: Math.max(10, made[i] / most * 34) })),
        small(sayDay(d, ctx.locale, { weekday: "narrow" }), { label: sayDay(d, ctx.locale, { weekday: "long" }) + ", " + count(made[i], "side"), ...(d === today ? { weight: "semibold", color: INK } : {}) })))));
    const pick = (action, names, at, columns) => VStack({ spacing: 8, maxWidth: "infinity" }, daysFrom(0, Math.ceil(names.length / columns)).map(row => HStack({ spacing: 8, maxWidth: "infinity" }, names.slice(row * columns, (row + 1) * columns).map((label, i) => {
      const to = row * columns + i, on = to === at;
      return Button({ action, args: { to }, label: label + (on ? ", chosen" : "") }, ZStack({ height: 36, maxWidth: "infinity", background: on ? INK : GLASS, clip: "capsule" }, t(label, 15, on ? "semibold" : "regular", { color: on ? GROUND : INK })));
    }))));
    return root(HStack({ spacing: 0, align: "top", ...FULL }, box(0, 0, lw, h, large), VStack({ align: "leading", spacing: 0, padding: 20, width: lw, height: h }, strip, Spacer({ minLength: 8 }),
      t("Record player", 15, "semibold", { padding: { bottom: 8 } }), pick("player", PLAYERS.map(p => p[0]), player, 3), Spacer({ minLength: 8 }), t("Room", 15, "semibold", { padding: { bottom: 8 } }), pick("room", ROOMS.map(p => p[0]), r, 2))));
  },
  leftOut: { small: ["player", "room", "lamp", "refresh"], medium: ["room", "lamp", "refresh"] },
  extraWide: ctx => widget.render(ctx),
  lockScreen: {
    circular: ctx => { const n = now(ctx); return Gauge({ value: n.gone, min: 0, max: 1, label: "Side", valueLabel: n.side, style: "circularCapacity" }); },
    rectangular: ctx => { const n = now(ctx), s = ctx.state, g = songOf(ctx); return VStack({ align: "leading", spacing: 0, maxWidth: "infinity", frameAlign: "leading" }, Text(g && !n.on ? g.title : "Side " + n.side, { font: 15, weight: "semibold", lineLimit: 1, privacy: !!g && !n.on }),
      n.on ? Text({ timerInterval: [s.start, s.end], countsDown: true, font: 15, monospacedDigit: true }) : Text(g ? g.artist : n.over ? "The side is over" : SIDE + " min to play", { font: 15, lineLimit: 1, privacy: !!g }),
      n.on ? Progress({ timerInterval: [s.start, s.end], countsDown: false }) : Progress({ value: n.gone, total: 1 })); },
    inline: ctx => { const n = now(ctx); return n.on ? HStack(Text("Side " + n.side), Text({ date: ctx.state.end, style: "timer" })) : Text(n.over ? "Side " + n.side + " is over" : "Side " + n.side + ", " + SIDE + " min"); },
  },
  control: ctx => { const n = now(ctx); return { title: "Play or lift", value: "Side " + n.next, icon: "music-note", action: "toggle" }; },
};
