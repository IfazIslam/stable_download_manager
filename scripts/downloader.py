import argparse
import json
import os
import re
import shutil
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")

USER_AGENT = (
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) "
    "AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
)


def emit(payload: dict) -> None:
    print(json.dumps(payload, ensure_ascii=True), flush=True)


class QuietLogger:
    def debug(self, _msg: str) -> None:
        pass

    def info(self, _msg: str) -> None:
        pass

    def warning(self, _msg: str) -> None:
        pass

    def error(self, _msg: str) -> None:
        pass


def resolve_ffmpeg() -> str | None:
    ffmpeg_path = shutil.which("ffmpeg")
    if not ffmpeg_path:
        try:
            import imageio_ffmpeg

            ffmpeg_path = imageio_ffmpeg.get_ffmpeg_exe()
        except Exception:
            ffmpeg_path = None
    return ffmpeg_path


def is_media_platform_url(url: str) -> bool:
    low = url.lower()
    media_hosts = (
        "youtube.com",
        "youtu.be",
        "facebook.com",
        "fb.watch",
        "m.facebook.com",
        "instagram.com",
        "instagr.am",
        "vimeo.com",
        "tiktok.com",
        "twitter.com",
        "x.com",
        "dailymotion.com",
        "twitch.tv",
    )
    return any(h in low for h in media_hosts)


def sanitize_filename(name: str) -> str:
    cleaned = re.sub(r'[<>:"/\\|?*\x00-\x1f]', "_", name).strip().strip(".")
    return cleaned or "download"


def filename_from_headers_or_url(url: str, headers) -> str:
    if headers:
        cd = headers.get("Content-Disposition") or headers.get("content-disposition")
        if cd:
            m_utf8 = re.search(r"filename\*\s*=\s*UTF-8''([^;]+)", cd, re.IGNORECASE)
            if m_utf8:
                return sanitize_filename(urllib.parse.unquote(m_utf8.group(1)))
            m_basic = re.search(r'filename\s*=\s*"?([^";]+)"?', cd, re.IGNORECASE)
            if m_basic:
                return sanitize_filename(m_basic.group(1).strip())
    parsed = urllib.parse.urlparse(url)
    base = os.path.basename(urllib.parse.unquote(parsed.path))
    return sanitize_filename(base) if base else "download.bin"


def probe_direct_url(url: str) -> tuple[str, int]:
    req = urllib.request.Request(url, method="HEAD", headers={"User-Agent": USER_AGENT})
    try:
        with urllib.request.urlopen(req, timeout=12) as resp:
            name = filename_from_headers_or_url(resp.geturl() or url, resp.headers)
            length = int(resp.headers.get("Content-Length") or 0)
            return name, length
    except Exception:
        req_get = urllib.request.Request(
            url,
            method="GET",
            headers={"User-Agent": USER_AGENT, "Range": "bytes=0-0"},
        )
        with urllib.request.urlopen(req_get, timeout=12) as resp:
            name = filename_from_headers_or_url(resp.geturl() or url, resp.headers)
            cr = resp.headers.get("Content-Range") or ""
            total = 0
            if "/" in cr:
                try:
                    total = int(cr.rsplit("/", 1)[1].strip())
                except ValueError:
                    total = 0
            if total == 0:
                total = int(resp.headers.get("Content-Length") or 0)
            return name, total


def analyze_url(url: str, ffmpeg_path: str | None) -> int:
    if not is_media_platform_url(url):
        # Try direct probe first for standard file links (zip, pdf, exe, etc.)
        try:
            name, length = probe_direct_url(url)
            sz_str = f" (~{length / (1024 * 1024):.1f} MB)" if length > 0 else ""
            emit(
                {
                    "type": "formats",
                    "title": name,
                    "formats": [
                        {
                            "label": f"Direct File{sz_str}",
                            "format_spec": "direct",
                        }
                    ],
                }
            )
            return 0
        except Exception:
            pass

    try:
        import yt_dlp
    except ImportError as exc:
        emit({"type": "error", "message": f"yt-dlp not installed: {exc}"})
        return 1

    ydl_opts = {
        "quiet": True,
        "no_warnings": True,
        "noplaylist": True,
        "logger": QuietLogger(),
        "http_headers": {"User-Agent": USER_AGENT},
    }

    try:
        with yt_dlp.YoutubeDL(ydl_opts) as ydl:
            info = ydl.extract_info(url, download=False)

        if not isinstance(info, dict):
            emit({"type": "formats", "title": url, "formats": []})
            return 0

        title = info.get("title") or url
        raw_formats = info.get("formats") or []

        heights_seen: dict[int, int] = {}
        for f in raw_formats:
            h = f.get("height")
            vcodec = f.get("vcodec")
            if h and vcodec != "none":
                sz = int(f.get("filesize") or f.get("filesize_approx") or 0)
                if h not in heights_seen or sz > heights_seen[h]:
                    heights_seen[h] = sz

        options = []
        if ffmpeg_path:
            options.append(
                {
                    "label": "Max Available (Best Video + Audio)",
                    "format_spec": "bv*+ba/b/bv*",
                }
            )
            for h in sorted(heights_seen.keys(), reverse=True):
                if h < 144:
                    continue
                sz = heights_seen[h]
                sz_str = f" (~{sz / (1024 * 1024):.1f} MB)" if sz > 0 else ""
                tag = "4K" if h >= 2160 else ("2K" if h >= 1440 else "")
                label = f"{h}p {tag}{sz_str}".replace("  ", " ").strip()
                options.append(
                    {
                        "label": label,
                        "format_spec": f"bv*[height<={h}]+ba/b[height<={h}]/bv*[height<={h}]/bv*+ba/b",
                    }
                )
            options.append(
                {
                    "label": "Audio Only (Best Audio)",
                    "format_spec": "ba/b",
                }
            )
        else:
            options.append({"label": "Best Available", "format_spec": "b/bv*"})
            for h in sorted(heights_seen.keys(), reverse=True):
                if h < 144:
                    continue
                options.append(
                    {
                        "label": f"{h}p",
                        "format_spec": f"b[height<={h}]/bv*[height<={h}]/b",
                    }
                )

        emit({"type": "formats", "title": title, "formats": options})
        return 0
    except Exception as exc:
        # Fallback to direct URL probe if yt-dlp doesn't support it
        try:
            name, length = probe_direct_url(url)
            sz_str = f" (~{length / (1024 * 1024):.1f} MB)" if length > 0 else ""
            emit(
                {
                    "type": "formats",
                    "title": name,
                    "formats": [{"label": f"Direct File{sz_str}", "format_spec": "direct"}],
                }
            )
            return 0
        except Exception:
            emit({"type": "error", "message": str(exc)})
            return 1


def download_direct_file(
    url: str,
    out_dir: str,
    temp_dir: str,
    custom_filename: str,
    rate_limit_bps: int = 0,
) -> int:
    os.makedirs(out_dir, exist_ok=True)
    os.makedirs(temp_dir, exist_ok=True)

    probe_name, probe_total = probe_direct_url(url)
    final_name = sanitize_filename(custom_filename) if custom_filename.strip() else probe_name
    part_path = os.path.join(out_dir, f"{final_name}.part")
    final_path = os.path.join(out_dir, final_name)

    existing = os.path.getsize(part_path) if os.path.exists(part_path) else 0
    headers = {"User-Agent": USER_AGENT}
    if existing > 0:
        headers["Range"] = f"bytes={existing}-"

    req = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(req, timeout=30) as resp:
        status_code = getattr(resp, "status", 200)
        if status_code != 206:
            existing = 0
        content_len = int(resp.headers.get("Content-Length") or 0)
        total_bytes = (existing + content_len) if content_len > 0 else probe_total

        emit(
            {
                "type": "info",
                "title": final_name,
                "total_bytes": total_bytes,
            }
        )

        mode = "ab" if existing > 0 and status_code == 206 else "wb"
        downloaded = existing
        last_emit = 0.0
        win_start = time.monotonic()
        win_bytes = 0

        with open(part_path, mode) as f:
            rl_start = time.monotonic()
            rl_bytes = 0
            while True:
                chunk = resp.read(128 * 1024)
                if not chunk:
                    break
                f.write(chunk)
                downloaded += len(chunk)
                win_bytes += len(chunk)
                if rate_limit_bps > 0:
                    rl_bytes += len(chunk)
                    expected = rl_bytes / float(rate_limit_bps)
                    elapsed = time.monotonic() - rl_start
                    if expected > elapsed:
                        time.sleep(min(expected - elapsed, 1.0))

                now = time.monotonic()
                if now - last_emit >= 0.10:
                    dt = max(now - win_start, 0.001)
                    speed = win_bytes / dt
                    if dt > 1.5:
                        win_start = now
                        win_bytes = 0
                    emit(
                        {
                            "type": "progress",
                            "title": final_name,
                            "filename": final_name,
                            "downloaded_bytes": downloaded,
                            "total_bytes": max(total_bytes, downloaded),
                            "speed": speed,
                        }
                    )
                    last_emit = now

    if os.path.exists(final_path):
        stem, ext = os.path.splitext(final_name)
        idx = 1
        while os.path.exists(os.path.join(out_dir, f"{stem} ({idx}){ext}")):
            idx += 1
        final_name = f"{stem} ({idx}){ext}"
        final_path = os.path.join(out_dir, final_name)

    os.replace(part_path, final_path)
    cleanup_temp_dir(temp_dir, out_dir)
    final_size = os.path.getsize(final_path) if os.path.exists(final_path) else downloaded

    emit(
        {
            "type": "finished",
            "title": final_name,
            "filename": final_name,
            "total_bytes": final_size,
        }
    )
    return 0


def cleanup_temp_dir(temp_dir: str, out_dir: str) -> None:
    if os.path.abspath(temp_dir) != os.path.abspath(out_dir):
        shutil.rmtree(temp_dir, ignore_errors=True)
        parent_dir = os.path.dirname(os.path.abspath(temp_dir))
        if parent_dir and os.path.isdir(parent_dir):
            try:
                os.rmdir(parent_dir)
            except OSError:
                pass


def main() -> int:
    parser = argparse.ArgumentParser(description="Stable Download Manager Python worker")
    parser.add_argument("--url", required=True, help="Media or file URL to download")
    parser.add_argument("--out-dir", default=".", help="Final destination directory")
    parser.add_argument("--temp-dir", default="", help="Temporary chunk/partial directory")
    parser.add_argument("--format", default="", help="Optional yt-dlp format selector or 'direct'")
    parser.add_argument("--filename", default="", help="Optional custom output filename")
    parser.add_argument("--segments", type=int, default=8, help="Concurrent fragment downloads")
    parser.add_argument("--rate-limit", type=int, default=0, help="Speed limit in bytes/sec (0 = unlimited)")
    parser.add_argument("--analyze", action="store_true", help="Analyze URL and list resolutions")
    args = parser.parse_args()

    ffmpeg_path = resolve_ffmpeg()

    if args.analyze:
        return analyze_url(args.url, ffmpeg_path)

    os.makedirs(args.out_dir, exist_ok=True)
    temp_dir = args.temp_dir.strip() or args.out_dir
    os.makedirs(temp_dir, exist_ok=True)

    if args.format.strip() == "direct" or (not is_media_platform_url(args.url) and not args.format.strip()):
        try:
            return download_direct_file(
                args.url, args.out_dir, temp_dir, args.filename, max(0, args.rate_limit)
            )
        except Exception as exc:
            if args.format.strip() == "direct":
                emit({"type": "error", "message": str(exc)})
                return 1
            # Otherwise fall through to yt_dlp

    try:
        import yt_dlp
    except ImportError as exc:
        emit({"type": "error", "message": f"yt-dlp not installed: {exc}"})
        return 1

    fmt = args.format.strip() or ("bv*+ba/b/bv*" if ffmpeg_path else "b/bv*")
    custom_stem = sanitize_filename(os.path.splitext(args.filename.strip())[0]) if args.filename.strip() else ""
    outtmpl = f"{custom_stem}.%(ext)s" if custom_stem else "%(title)s.%(ext)s"

    state = {
        "title": custom_stem or args.url,
        "final_filepath": None,
        "last_total": 0,
        "completed_bytes": 0,
        "max_dl": 0,
        "max_total": 0,
        "last_emit": 0.0,
    }

    def progress_hook(d: dict) -> None:
        status = d.get("status")
        filename = d.get("filename") or d.get("info_dict", {}).get("_filename")
        if filename:
            state["final_filepath"] = filename

        if status == "downloading":
            downloaded = int(d.get("downloaded_bytes") or 0)
            total = int(d.get("total_bytes") or d.get("total_bytes_estimate") or 0)

            overall_dl = max(state["max_dl"], state["completed_bytes"] + downloaded)
            overall_total = max(
                state["max_total"],
                state["last_total"],
                state["completed_bytes"] + total,
                overall_dl,
            )
            state["max_dl"] = overall_dl
            state["max_total"] = overall_total
            if overall_total > 0:
                state["last_total"] = overall_total

            now = time.monotonic()
            if now - state["last_emit"] < 0.10 and overall_dl < overall_total:
                return
            state["last_emit"] = now

            speed = float(d.get("speed") or 0.0)
            emit(
                {
                    "type": "progress",
                    "title": state["title"],
                    "filename": os.path.basename(filename) if filename else None,
                    "downloaded_bytes": overall_dl,
                    "total_bytes": overall_total,
                    "speed": speed,
                }
            )
        elif status == "finished":
            disk_size = 0
            if filename and os.path.exists(filename):
                disk_size = os.path.getsize(filename)
            stream_total = int(
                d.get("total_bytes")
                or d.get("downloaded_bytes")
                or disk_size
                or 0
            )
            state["completed_bytes"] += stream_total
            overall_dl = max(state["max_dl"], state["completed_bytes"])
            overall_total = max(state["max_total"], state["last_total"], overall_dl)
            state["max_dl"] = overall_dl
            state["max_total"] = overall_total
            state["last_emit"] = time.monotonic()
            emit(
                {
                    "type": "progress",
                    "title": state["title"],
                    "filename": os.path.basename(filename) if filename else None,
                    "downloaded_bytes": overall_dl,
                    "total_bytes": overall_total,
                    "speed": 0.0,
                }
            )

    def postprocessor_hook(d: dict) -> None:
        if d.get("status") == "finished":
            info = d.get("info_dict") or {}
            fp = info.get("filepath") or info.get("_filename")
            if fp:
                state["final_filepath"] = fp

    ydl_opts = {
        "format": fmt,
        "paths": {"home": args.out_dir, "temp": args.out_dir},
        "outtmpl": outtmpl,
        "continuedl": True,
        "nopart": False,
        "noplaylist": True,
        "quiet": True,
        "no_warnings": True,
        "noprogress": True,
        "logger": QuietLogger(),
        "http_headers": {"User-Agent": USER_AGENT},
        "concurrent_fragment_downloads": max(1, min(args.segments, 32)),
        "http_chunk_size": 10 * 1024 * 1024,
        "progress_hooks": [progress_hook],
        "postprocessor_hooks": [postprocessor_hook],
    }
    if args.rate_limit > 0:
        ydl_opts["ratelimit"] = args.rate_limit
    if ffmpeg_path:
        ydl_opts["ffmpeg_location"] = ffmpeg_path
        ydl_opts["merge_output_format"] = "mp4"

    try:
        with yt_dlp.YoutubeDL(ydl_opts) as ydl:
            info = ydl.extract_info(args.url, download=False)
            if isinstance(info, dict):
                state["title"] = custom_stem or info.get("title") or args.url
                req_formats = info.get("requested_formats") or []
                if req_formats:
                    total_est = sum(
                        int(f.get("filesize") or f.get("filesize_approx") or 0)
                        for f in req_formats
                    )
                else:
                    total_est = int(info.get("filesize") or info.get("filesize_approx") or 0)
                if total_est > 0:
                    state["last_total"] = total_est
                    state["max_total"] = total_est
                emit(
                    {
                        "type": "info",
                        "title": state["title"],
                        "total_bytes": total_est,
                    }
                )
            ydl.download([args.url])

        final_fp = state["final_filepath"]
        final_size = state["last_total"]
        if final_fp and os.path.exists(final_fp):
            final_size = os.path.getsize(final_fp)

        cleanup_temp_dir(temp_dir, args.out_dir)

        emit(
            {
                "type": "finished",
                "title": state["title"],
                "filename": os.path.basename(final_fp) if final_fp else None,
                "total_bytes": final_size,
            }
        )
        return 0
    except Exception as exc:
        emit({"type": "error", "message": str(exc)})
        return 1


if __name__ == "__main__":
    sys.exit(main())
