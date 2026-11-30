const BRIDGE_URL = "http://127.0.0.1:48620";

const statusEl = document.getElementById("status");
const urlInput = document.getElementById("urlInput");
const pasteBtn = document.getElementById("pasteBtn");
const sendBtn = document.getElementById("sendBtn");
const tabBtn = document.getElementById("tabBtn");
const interceptToggle = document.getElementById("interceptToggle");
const feedbackEl = document.getElementById("feedback");

function isMediaUrl(url) {
  const low = (url || "").toLowerCase();
  return (
    low.includes("youtube.com/watch") ||
    low.includes("youtube.com/shorts") ||
    low.includes("youtu.be/") ||
    low.includes("facebook.com") ||
    low.includes("fb.watch") ||
    low.includes("instagram.com") ||
    low.includes("vimeo.com") ||
    low.includes("tiktok.com")
  );
}

async function checkBridge() {
  try {
    const res = await fetch(`${BRIDGE_URL}/ping`);
    if (res.ok) {
      statusEl.textContent = "App Connected";
      statusEl.className = "status online";
      return true;
    }
  } catch (_) {}
  statusEl.textContent = "App Offline";
  statusEl.className = "status offline";
  return false;
}

async function sendUrl(url) {
  const trimmed = (url || "").trim();
  if (!trimmed) {
    feedbackEl.style.color = "#f26c72";
    feedbackEl.textContent = "Please paste or enter a URL first.";
    return;
  }
  try {
    const res = await fetch(`${BRIDGE_URL}/capture`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ url: trimmed, source: "firefox-popup" })
    });
    if (res.ok) {
      feedbackEl.style.color = "#5cd692";
      feedbackEl.textContent = "Sent to Stable Download Manager!";
    } else {
      throw new Error("Rejected by app");
    }
  } catch (_) {
    feedbackEl.style.color = "#f26c72";
    feedbackEl.textContent = "Could not reach app. Is Stable Download Manager open?";
  }
}

pasteBtn.addEventListener("click", async () => {
  try {
    const text = await navigator.clipboard.readText();
    urlInput.value = text.trim();
    await sendUrl(urlInput.value);
  } catch (_) {
    feedbackEl.style.color = "#f5c64e";
    feedbackEl.textContent = "Clipboard read blocked — paste into the box and click Send URL.";
  }
});

sendBtn.addEventListener("click", () => sendUrl(urlInput.value));

tabBtn.addEventListener("click", async () => {
  const tabs = await browser.tabs.query({ active: true, currentWindow: true });
  if (tabs && tabs[0] && tabs[0].url) {
    urlInput.value = tabs[0].url;
    await sendUrl(tabs[0].url);
  }
});

browser.tabs.query({ active: true, currentWindow: true }).then((tabs) => {
  if (tabs && tabs[0] && tabs[0].url && isMediaUrl(tabs[0].url)) {
    urlInput.value = tabs[0].url;
    tabBtn.textContent = "Download Current Video";
  }
});

browser.storage.local.get({ autoIntercept: true }).then((items) => {
  interceptToggle.checked = items.autoIntercept;
});

interceptToggle.addEventListener("change", () => {
  browser.storage.local.set({ autoIntercept: interceptToggle.checked });
});

checkBridge();
