// Track Alt+Click bypass so users can hold Alt to keep a single download in the browser
document.addEventListener(
  'click',
  (ev) => {
    if (!ev.altKey) return;
    const link = ev.target?.closest?.('a[href]');
    if (link) {
      chrome.runtime.sendMessage({ type: 'altClick' }).catch(() => {});
    }
  },
  true
);
