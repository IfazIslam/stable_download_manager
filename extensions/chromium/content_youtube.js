(() => {
  const BTN_ID = "sdm-yt-download-btn";
  const MENU_ID = "sdm-yt-download-menu";
  const STYLE_ID = "sdm-yt-style";

  const RESOLUTIONS = [
    { label: "Max Available", badge: "BEST", spec: "bv*+ba/b/bv*" },
    { label: "2160p", badge: "4K", spec: "bv*[height<=2160]+ba/b[height<=2160]/bv*+ba/b" },
    { label: "1440p", badge: "2K", spec: "bv*[height<=1440]+ba/b[height<=1440]/bv*+ba/b" },
    { label: "1080p", badge: "HD", spec: "bv*[height<=1080]+ba/b[height<=1080]/bv*+ba/b" },
    { label: "720p", badge: "HD", spec: "bv*[height<=720]+ba/b[height<=720]/bv*+ba/b" },
    { label: "480p", badge: "SD", spec: "bv*[height<=480]+ba/b[height<=480]/bv*+ba/b" },
    { label: "360p", badge: "SD", spec: "bv*[height<=360]+ba/b[height<=360]/bv*+ba/b" },
    { label: "Audio Only", badge: "MP3/M4A", spec: "ba/b" }
  ];

  function injectStyles() {
    if (document.getElementById(STYLE_ID)) return;
    const style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent = `
      #${BTN_ID} {
        display: inline-flex !important;
        align-items: center;
        justify-content: center;
        position: relative;
        vertical-align: top;
      }
      #${BTN_ID} svg {
        width: 22px;
        height: 22px;
        fill: #ffffff;
        pointer-events: none;
        transition: transform 0.15s ease;
      }
      #${BTN_ID}:hover svg {
        transform: translateY(1px);
      }
      #${MENU_ID} {
        position: fixed;
        width: 236px;
        background: rgba(24, 24, 28, 0.92);
        backdrop-filter: blur(18px);
        -webkit-backdrop-filter: blur(18px);
        border: 1px solid rgba(255, 255, 255, 0.16);
        border-radius: 12px;
        padding: 6px;
        z-index: 2147483647;
        box-shadow: 0 12px 34px rgba(0, 0, 0, 0.58);
        font-family: "YouTube Sans", "Roboto", Arial, sans-serif;
        color: #fff;
        display: none;
      }
      #${MENU_ID}.open {
        display: block;
      }
      .sdm-yt-header {
        font-size: 12px;
        font-weight: 600;
        color: rgba(255, 255, 255, 0.72);
        padding: 6px 10px 8px;
        border-bottom: 1px solid rgba(255, 255, 255, 0.1);
        margin-bottom: 4px;
      }
      .sdm-yt-item {
        display: flex;
        align-items: center;
        justify-content: space-between;
        padding: 7px 10px;
        border-radius: 8px;
        font-size: 13px;
        cursor: pointer;
        transition: background 0.12s ease;
      }
      .sdm-yt-item:hover {
        background: rgba(255, 255, 255, 0.15);
      }
      .sdm-yt-badge {
        font-size: 10px;
        font-weight: 700;
        padding: 2px 6px;
        border-radius: 4px;
        background: rgba(255, 255, 255, 0.14);
        color: #f1f1f1;
      }
      .sdm-yt-toast {
        position: fixed;
        bottom: 76px;
        left: 50%;
        transform: translateX(-50%);
        background: rgba(24, 24, 28, 0.94);
        color: #fff;
        padding: 9px 18px;
        border-radius: 20px;
        font-size: 13px;
        font-family: "Roboto", Arial, sans-serif;
        z-index: 2147483647;
        pointer-events: none;
        box-shadow: 0 6px 20px rgba(0, 0, 0, 0.5);
      }
    `;
    document.head.appendChild(style);
  }

  function showToast(text) {
    const toast = document.createElement("div");
    toast.className = "sdm-yt-toast";
    toast.textContent = text;
    document.body.appendChild(toast);
    setTimeout(() => toast.remove(), 2600);
  }

  function sendDownload(spec, label) {
    const payload = {
      url: window.location.href,
      title: document.title,
      format_spec: spec,
      source: "youtube-player"
    };
    const api = typeof browser !== "undefined" ? browser : chrome;
    try {
      const maybePromise = api.runtime.sendMessage({ type: "sdm-capture", payload }, (resp) => {
        if (resp && resp.ok) {
          showToast(`Choose save location (${label}) in Stable Download Manager`);
        } else {
          showToast("Open Stable Download Manager to start download");
        }
      });
      if (maybePromise && typeof maybePromise.then === "function") {
        maybePromise
          .then((resp) => {
            if (resp && resp.ok) {
              showToast(`Choose save location (${label}) in Stable Download Manager`);
            } else {
              showToast("Open Stable Download Manager to start download");
            }
          })
          .catch(() => showToast("Open Stable Download Manager to start download"));
      }
    } catch (_) {
      showToast("Open Stable Download Manager to start download");
    }
  }

  function ensureMenu() {
    let menu = document.getElementById(MENU_ID);
    if (menu) return menu;

    menu = document.createElement("div");
    menu.id = MENU_ID;

    const hdr = document.createElement("div");
    hdr.className = "sdm-yt-header";
    hdr.textContent = "Download Quality";
    menu.appendChild(hdr);

    for (const opt of RESOLUTIONS) {
      const row = document.createElement("div");
      row.className = "sdm-yt-item";
      const lbl = document.createElement("span");
      lbl.textContent = opt.label;
      const badge = document.createElement("span");
      badge.className = "sdm-yt-badge";
      badge.textContent = opt.badge;
      row.appendChild(lbl);
      row.appendChild(badge);
      row.addEventListener("click", (e) => {
        e.stopPropagation();
        menu.classList.remove("open");
        sendDownload(opt.spec, opt.label);
      });
      menu.appendChild(row);
    }

    document.body.appendChild(menu);
    document.addEventListener("click", (e) => {
      if (!menu.contains(e.target) && !e.target.closest(`#${BTN_ID}`)) {
        menu.classList.remove("open");
      }
    });
    return menu;
  }

  function mountButton() {
    const controls =
      document.querySelector("ytd-watch-flexy #movie_player .ytp-right-controls") ||
      document.querySelector("#movie_player .ytp-right-controls");
    if (!controls) return;

    injectStyles();
    const menu = ensureMenu();

    if (!controls.querySelector(`#${BTN_ID}`)) {
      const old = document.getElementById(BTN_ID);
      if (old) old.remove();

      const btn = document.createElement("button");
      btn.id = BTN_ID;
      btn.type = "button";
      btn.className = "ytp-button";
      btn.title = "Download with Stable Download Manager";
      btn.setAttribute("aria-label", "Download with Stable Download Manager");

      const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
      svg.setAttribute("viewBox", "0 0 24 24");
      const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
      path.setAttribute(
        "d",
        "M12 3a1 1 0 0 1 1 1v8.59l2.3-2.3a1 1 0 1 1 1.4 1.42l-4 4a1 1 0 0 1-1.4 0l-4-4a1 1 0 1 1 1.4-1.42L11 12.59V4a1 1 0 0 1 1-1zm-7 14a1 1 0 0 1 1 1v1h12v-1a1 1 0 1 1 2 0v2a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z"
      );
      svg.appendChild(path);
      btn.appendChild(svg);

      btn.addEventListener("click", (e) => {
        e.preventDefault();
        e.stopPropagation();
        const isOpen = menu.classList.toggle("open");
        if (isOpen) {
          const r = btn.getBoundingClientRect();
          menu.style.left = `${Math.max(12, Math.min(window.innerWidth - 248, r.right - 236))}px`;
          menu.style.bottom = `${Math.max(12, window.innerHeight - r.top + 10)}px`;
        }
      });

      controls.insertBefore(btn, controls.firstChild);
    }
  }

  mountButton();
  window.addEventListener("yt-navigate-finish", () => setTimeout(mountButton, 300));
  const observer = new MutationObserver(() => {
    const controls =
      document.querySelector("ytd-watch-flexy #movie_player .ytp-right-controls") ||
      document.querySelector("#movie_player .ytp-right-controls");
    if (controls && !controls.querySelector(`#${BTN_ID}`)) {
      mountButton();
    }
  });
  observer.observe(document.documentElement, { childList: true, subtree: true });
})();
