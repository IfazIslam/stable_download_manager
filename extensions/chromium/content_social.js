(() => {
  const STYLE_ID = "sdm-social-style";
  const WRAP_ATTR = "data-sdm-attached";
  const RESOLUTIONS = [
    { label: "Max Available", badge: "BEST", spec: "bv*+ba/b/bv*" },
    { label: "1080p", badge: "HD", spec: "bv*[height<=1080]+ba/b[height<=1080]/bv*+ba/b" },
    { label: "720p", badge: "HD", spec: "bv*[height<=720]+ba/b[height<=720]/bv*+ba/b" },
    { label: "480p", badge: "SD", spec: "bv*[height<=480]+ba/b[height<=480]/bv*+ba/b" },
    { label: "Audio Only", badge: "M4A/MP3", spec: "ba/b" }
  ];

  function injectStyles() {
    if (document.getElementById(STYLE_ID)) return;
    const style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent = `
      .sdm-social-wrap {
        position: absolute;
        bottom: 46px;
        right: 12px;
        z-index: 9999;
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Arial, sans-serif;
      }
      .sdm-social-btn {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 32px;
        height: 32px;
        padding: 0;
        border-radius: 50%;
        border: 1px solid rgba(255, 255, 255, 0.16);
        background: rgba(20, 22, 26, 0.72);
        backdrop-filter: blur(10px);
        -webkit-backdrop-filter: blur(10px);
        color: #fff;
        cursor: pointer;
        box-shadow: 0 2px 10px rgba(0, 0, 0, 0.32);
        transition: transform 0.12s ease, background 0.15s ease;
      }
      .sdm-social-btn:hover {
        background: rgba(48, 124, 230, 0.9);
        transform: scale(1.06);
      }
      .sdm-social-btn svg {
        width: 16px;
        height: 16px;
        fill: #fff;
        pointer-events: none;
      }
      .sdm-social-menu {
        position: fixed;
        width: 205px;
        background: rgba(24, 26, 32, 0.94);
        backdrop-filter: blur(16px);
        -webkit-backdrop-filter: blur(16px);
        border: 1px solid rgba(255, 255, 255, 0.16);
        border-radius: 12px;
        padding: 6px;
        z-index: 2147483647;
        box-shadow: 0 10px 28px rgba(0, 0, 0, 0.5);
        color: #fff;
        display: none;
      }
      .sdm-social-menu.open {
        display: block;
      }
      .sdm-social-item {
        display: flex;
        align-items: center;
        justify-content: space-between;
        padding: 7px 10px;
        border-radius: 8px;
        font-size: 12.5px;
        cursor: pointer;
      }
      .sdm-social-item:hover {
        background: rgba(255, 255, 255, 0.14);
      }
      .sdm-social-badge {
        font-size: 10px;
        font-weight: 700;
        padding: 2px 6px;
        border-radius: 4px;
        background: rgba(255, 255, 255, 0.14);
      }
    `;
    document.head.appendChild(style);
  }

  function resolveVideoUrl(videoEl) {
    const cur = window.location.href;
    if (/\/(reel|reels|p|videos|watch)\b/i.test(cur)) {
      return cur;
    }
    const card = videoEl.closest("article, [role='article'], div[data-pagelet]");
    if (card) {
      const links = card.querySelectorAll("a[href]");
      for (const a of links) {
        if (/\/(reel|reels|p|videos|watch)\b/i.test(a.href)) {
          return a.href;
        }
      }
    }
    return cur;
  }

  function sendDownload(videoEl, spec) {
    const isIg = window.location.hostname.includes("instagram.com");
    const payload = {
      url: resolveVideoUrl(videoEl),
      title: document.title,
      format_spec: spec,
      source: isIg ? "instagram-player" : "facebook-player"
    };
    const api = typeof browser !== "undefined" ? browser : chrome;
    api.runtime.sendMessage({ type: "sdm-capture", payload }, () => {});
  }

  function attachToVideo(video) {
    if (video.getAttribute(WRAP_ATTR)) return;
    const rect = video.getBoundingClientRect();
    if (rect.width < 160 || rect.height < 160) return;

    const host = video.parentElement;
    if (!host) return;
    if (getComputedStyle(host).position === "static") {
      host.style.position = "relative";
    }
    video.setAttribute(WRAP_ATTR, "1");

    const wrap = document.createElement("div");
    wrap.className = "sdm-social-wrap";

    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "sdm-social-btn";
    btn.title = "Download with Stable Download Manager";

    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute(
      "d",
      "M12 3a1 1 0 0 1 1 1v8.59l2.3-2.3a1 1 0 1 1 1.4 1.42l-4 4a1 1 0 0 1-1.4 0l-4-4a1 1 0 1 1 1.4-1.42L11 12.59V4a1 1 0 0 1 1-1zm-7 14a1 1 0 0 1 1 1v1h12v-1a1 1 0 1 1 2 0v2a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z"
    );
    svg.appendChild(path);
    btn.appendChild(svg);

    const menu = document.createElement("div");
    menu.className = "sdm-social-menu";
    for (const opt of RESOLUTIONS) {
      const row = document.createElement("div");
      row.className = "sdm-social-item";
      const lbl = document.createElement("span");
      lbl.textContent = opt.label;
      const badge = document.createElement("span");
      badge.className = "sdm-social-badge";
      badge.textContent = opt.badge;
      row.appendChild(lbl);
      row.appendChild(badge);
      row.addEventListener("click", (e) => {
        e.preventDefault();
        e.stopPropagation();
        menu.classList.remove("open");
        sendDownload(video, opt.spec);
      });
      menu.appendChild(row);
    }

    btn.addEventListener("click", (e) => {
      e.preventDefault();
      e.stopPropagation();
      const isOpen = menu.classList.toggle("open");
      if (isOpen) {
        const r = btn.getBoundingClientRect();
        menu.style.left = `${Math.max(12, Math.min(window.innerWidth - 216, r.right - 205))}px`;
        menu.style.top = `${Math.max(12, r.top - 185)}px`;
      }
    });

    document.addEventListener("click", (e) => {
      if (!wrap.contains(e.target) && !menu.contains(e.target)) {
        menu.classList.remove("open");
      }
    });

    wrap.appendChild(btn);
    document.body.appendChild(menu);
    host.appendChild(wrap);
  }

  function scan() {
    injectStyles();
    document.querySelectorAll("video").forEach(attachToVideo);
  }

  scan();
  const obs = new MutationObserver(() => scan());
  obs.observe(document.documentElement, { childList: true, subtree: true });
})();
