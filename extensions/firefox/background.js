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

browser.runtime.onInstalled.addListener(() => {
  browser.storage.local.get({ autoIntercept: true }).then((items) => {
    browser.storage.local.set({ autoIntercept: items.autoIntercept });
  });
  browser.contextMenus.create({
    id: "sdm-download-link",
    title: "Download with Stable Download Manager",
    contexts: ["link", "video", "audio", "page"]
  });
});

browser.contextMenus.onClicked.addListener((info, tab) => {
  const targetUrl = info.linkUrl || info.srcUrl || info.pageUrl || (tab && tab.url);
  if (targetUrl && targetUrl.startsWith("http")) {
    sendToApp({ url: targetUrl, source: "firefox-menu" }).catch(() => {});
  }
});

browser.runtime.onMessage.addListener((msg) => {
  if (msg && msg.type === "sdm-capture" && msg.payload) {
    return sendToApp(msg.payload)
      .then((ok) => ({ ok }))
      .catch(() => ({ ok: false }));
  }
});

browser.downloads.onCreated.addListener(async (downloadItem) => {
  if (!downloadItem || capturedIds.has(downloadItem.id)) return;
  const url = downloadItem.url;
  if (!url || !url.startsWith("http")) return;

  const { autoIntercept } = await browser.storage.local.get({ autoIntercept: true });
  if (!autoIntercept) return;

  capturedIds.add(downloadItem.id);
  try {
    const cleanName = downloadItem.filename
      ? downloadItem.filename.split(/[\\/]/).pop()
      : null;
    const ok = await sendToApp({
      url,
      filename: cleanName,
      source: "firefox-intercept"
    });
    if (ok) {
      await browser.downloads.cancel(downloadItem.id);
      await browser.downloads.erase({ id: downloadItem.id });
    }
  } catch (_) {
    // App not running; Zen/Firefox handles download normally.
  }
});
