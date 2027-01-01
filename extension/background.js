// Carries words between YouTube's page and Tonearm on this computer, and nowhere else.
const post = (what, body) => fetch(`http://127.0.0.1:47824/${what}`, { method: 'POST', body });
const names = new Map(); // what each tab calls itself
let line = Promise.resolve(); // one after the other, or a tab that has closed could still play

const send = (what, body) => {
  if (what === 'order') return post(what, body);
  const sent = line.then(() => post(what, body));
  line = sent.catch(() => {});
  return sent;
};

chrome.runtime.onMessage.addListener(({ what, body }, { tab }, answer) => {
  names.set(tab.id, body.split('\n')[0]);
  send(what, body)
    .then(async (r) => {
      const order = r.ok ? await r.text() : null;
      if (order === 'show') {
        chrome.tabs.update(tab.id, { active: true });
        chrome.windows.update(tab.windowId, { focused: true });
      }
      answer(order === 'show' ? '' : order);
    })
    .catch(() => answer(null));
  return true;
});

// the page's own goodbye can get lost
chrome.tabs.onRemoved.addListener((id) => {
  if (names.has(id)) send('gone', `${names.get(id)}\n`).catch(() => {});
  names.delete(id);
});
