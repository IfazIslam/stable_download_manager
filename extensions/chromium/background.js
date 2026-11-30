const BRIDGE_URL = "http://127.0.0.1:48620";
const capturedIds = new Set();

async function sendToApp(payload) {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), 1200);
  try {
    const res = await fetch(`${BRIDGE_URL}/capture`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
      signal: ctrl.signal
    });
    return res.ok;
  } finally {
    clearTimeout(timer);
  }
}

chrome.runtime.onInstalled.addListener(() => {
  chrome.storage.local.get({ autoIntercept: true }, (items) => {
    chrome.storage.local.set({ autoIntercept: items.autoIntercept });
  });
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({
      id: "sdm-download-link",
      title: "Download with Stable Download Manager",
      contexts: ["link", "video", "audio", "page"]
    });
  });
});

chrome.contextMenus.onClicked.addListener((info, tab) => {
  const targetUrl = info.linkUrl || info.srcUrl || info.pageUrl || (tab && tab.url);
  if (targetUrl && targetUrl.startsWith("http")) {
    sendToApp({ url: targetUrl, source: "chromium-menu" }).catch(() => {});
  }
});

chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  if (msg && msg.type === "sdm-capture" && msg.payload) {
    sendToApp(msg.payload)
      .then((ok) => sendResponse({ ok }))
      .catch(() => sendResponse({ ok: false }));
    return true;
  }
});

chrome.downloads.onCreated.addListener(async (downloadItem) => {
  if (!downloadItem || capturedIds.has(downloadItem.id)) return;
  const url = downloadItem.finalUrl || downloadItem.url;
  if (!url || !url.startsWith("http")) return;

  const { autoIntercept } = await chrome.storage.local.get({ autoIntercept: true });
  if (!autoIntercept) return;

  capturedIds.add(downloadItem.id);
  try {
    const cleanName = downloadItem.filename
      ? downloadItem.filename.split(/[\\/]/).pop()
      : null;
    const ok = await sendToApp({
      url,
      filename: cleanName,
      source: "chromium-intercept"
    });
    if (ok) {
      chrome.downloads.cancel(downloadItem.id, () => {
        chrome.downloads.erase({ id: downloadItem.id });
      });
    }
  } catch (_) {
    // App not running; browser handles download normally.
  }
});
