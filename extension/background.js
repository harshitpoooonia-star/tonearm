// Carries words between YouTube's page and Tonearm on this computer, and nowhere else.
chrome.runtime.onMessage.addListener(({ what, body }, { tab }, answer) => {
  fetch(`http://127.0.0.1:47824/${what}`, { method: 'POST', body })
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
