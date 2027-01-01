// Between the page and the extension. While music plays it waits for Tonearm's answer; an answer that takes its time
// costs nothing, and unlike a timer it arrives at once in a tab that nobody looks at.
const me = crypto.randomUUID();
let now = '', waiting = false;

const ask = (what, body) => chrome.runtime.sendMessage({ what, body: `${me}\n${body}` }).catch(() => null);
const page = (order) => document.dispatchEvent(new CustomEvent('tonearm-do', { detail: order }));

document.addEventListener('tonearm-tab', ({ detail }) => {
  now = String(detail);
  ask('tab', now);
  follow();
});

async function follow() {
  if (waiting) return;
  waiting = true;
  let lost = false;
  while (now && chrome.runtime?.id) {
    const order = await ask('order', '');
    if (order === null) {
      // Tonearm isn't running, or its switch is off
      lost = true;
      await new Promise((r) => setTimeout(r, 15000));
    } else {
      if (lost) page('tell');
      lost = false;
      if (order) page(order);
    }
  }
  waiting = false;
}

addEventListener('pagehide', () => now && ask('gone', ''));
// back from the page before, as it was
addEventListener('pageshow', (e) => e.persisted && page('tell'));
