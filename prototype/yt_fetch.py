"""Cari dan unduh video Magic Chess Go Go 7 hari terakhir dari YouTube."""
import json
import os
import shutil
import subprocess
import sys
import urllib.parse
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CAND_PATH = ROOT / "data" / "yt" / "candidates.json"
VID_DIR = ROOT / "rekaman" / "yt"
FF_DIR = "D:/ffmpeg/bin"
MIN_DATE = "20261214"
MIN_DUR = 600
MAX_DUR = 2700
MIN_FREE_BYTES = 2 * 1024**3
MAX_VIDEOS = 2
QUERIES = [
    "magic chess go go",
    "magic chess gogo",
    "mcgg gameplay",
    "magic chess go go full match",
]


def _ytdlp_env():
    env = os.environ.copy()
    env["PYTHONWARNINGS"] = "ignore"
    return env


def _run_ytdlp(args, timeout=120):
    cmd = [sys.executable, "-m", "yt_dlp", "--js-runtimes", "node"] + args
    return subprocess.run(cmd, capture_output=True, text=True, env=_ytdlp_env(), timeout=timeout, encoding="utf-8", errors="replace")


def _check_challenge(text):
    low = (text or "").lower()
    return "sign in to confirm" in low or "not a bot" in low or "confirm you’re not a bot" in low


def _load_cands():
    if CAND_PATH.exists():
        return json.loads(CAND_PATH.read_text(encoding="utf-8"))
    return []


def _save_cands(items):
    CAND_PATH.parent.mkdir(parents=True, exist_ok=True)
    CAND_PATH.write_text(json.dumps(items, indent=2, ensure_ascii=False), encoding="utf-8")


def cmd_search():
    seen = {}
    for q in QUERIES:
        url = f"https://www.youtube.com/results?search_query={urllib.parse.quote_plus(q)}&sp=CAISBAgDEAE%253D"
        r = _run_ytdlp([url, "--flat-playlist", "--playlist-end", "60", "--print", "%(id)s\t%(duration)s\t%(channel)s\t%(title)s"], timeout=120)
        if _check_challenge(r.stderr):
            raise SystemExit("BOT_CHALLENGE: " + r.stderr.strip()[:400])
        for line in r.stdout.splitlines():
            parts = line.split("\t", 3)
            if len(parts) < 4:
                continue
            vid, dur_s, ch, title = parts
            if vid in seen or len(vid) != 11:
                continue
            try:
                dur = int(float(dur_s))
            except ValueError:
                continue
            if not (MIN_DUR <= dur <= MAX_DUR):
                continue
            low = title.lower()
            if "live" in low and dur > 2400:
                continue
            seen[vid] = {"id": vid, "url": f"https://www.youtube.com/watch?v={vid}", "title": title, "channel": ch, "duration": dur}
    print(f"kandidat unik berdurasi {MIN_DUR}-{MAX_DUR}s: {len(seen)}")

    existing = {c["id"]: c for c in _load_cands()}
    out = []
    # Ambil metadata sampai 20 kandidat valid untuk cadangan bila ada yang gagal/unusable
    for vid, info in seen.items():
        if len(out) >= 20:
            break
        if vid in existing and existing[vid].get("upload_date"):
            out.append(existing[vid])
            continue
        r = _run_ytdlp(["--skip-download", "--print", "%(upload_date)s\t%(width)s\t%(height)s", info["url"]], timeout=60)
        if _check_challenge(r.stderr):
            _save_cands(out)
            raise SystemExit("BOT_CHALLENGE: " + r.stderr.strip()[:400])
        line = next((ln for ln in r.stdout.splitlines() if "\t" in ln), "")
        if not line:
            print(f"skip {vid}: metadata kosong")
            continue
        up, w_s, h_s = (line.split("\t") + ["", "", ""])[:3]
        try:
            h = int(h_s)
        except ValueError:
            h = 0
        if up < MIN_DATE or h < 720:
            print(f"skip {vid}: date={up} h={h}")
            continue
        item = {**info, "upload_date": up, "height": h, "status": existing.get(vid, {}).get("status", "pending")}
        out.append(item)
        print(f"ok {vid}: {up} {h}p {info['duration']}s {info['channel']} | {info['title'][:60]}")

    _save_cands(out)
    print(f"tersimpan {len(out)} kandidat ke {CAND_PATH}")


def _video_files():
    if not VID_DIR.exists():
        return []
    return [p for p in VID_DIR.iterdir() if p.is_file() and p.suffix.lower() in (".mp4", ".mkv", ".webm")]


def cmd_download(vid):
    VID_DIR.mkdir(parents=True, exist_ok=True)
    vids = _video_files()
    existing_target = [p for p in vids if p.stem == vid]
    if existing_target:
        print(f"sudah ada: {existing_target[0]}")
        return
    if len(vids) >= MAX_VIDEOS:
        raise SystemExit(f"terlalu banyak video di disk ({len(vids)}): {[p.name for p in vids]}")

    url = f"https://www.youtube.com/watch?v={vid}"
    fmt = "bv*[height<=1080][vcodec^=avc1][fps<=30]/bv*[height<=1080][vcodec^=avc1]/bv*[height<=1080]"
    # Cek estimasi ukuran dulu agar ruang bebas D: tetap >= 2 GB setelah unduh
    pr = _run_ytdlp(["-f", fmt, "--skip-download", "--print", "%(filesize)s\t%(filesize_approx)s\t%(ext)s", url], timeout=60)
    if _check_challenge(pr.stderr):
        raise SystemExit("BOT_CHALLENGE: " + pr.stderr.strip()[:400])
    est = 0
    for ln in pr.stdout.splitlines():
        if "\t" in ln:
            f1, f2, _ = (ln.split("\t") + ["", "", ""])[:3]
            for s in (f1, f2):
                if s.isdigit():
                    est = int(s)
                    break
            break
    free = shutil.disk_usage("D:/").free
    if free - est < MIN_FREE_BYTES:
        raise SystemExit(f"DISK_LOW: free={free/1e9:.2f}GB est={est/1e9:.2f}GB")
    print(f"mengunduh {vid}: est={est/1e6:.1f}MB free={free/1e9:.2f}GB")

    r = _run_ytdlp([
        "--ffmpeg-location", FF_DIR,
        "-f", fmt,
        "--no-playlist",
        "--retries", "3",
        "-o", str(VID_DIR / "%(id)s.%(ext)s"),
        url,
    ], timeout=600)
    if _check_challenge(r.stderr):
        raise SystemExit("BOT_CHALLENGE: " + r.stderr.strip()[:400])
    if r.returncode != 0:
        raise SystemExit(f"DOWNLOAD_FAIL({r.returncode}): {r.stderr.strip()[-500:]}")
    found = [p for p in _video_files() if p.stem == vid]
    if not found:
        raise SystemExit("DOWNLOAD_FAIL: berkas tidak ditemukan")
    print(f"selesai: {found[0]} ({found[0].stat().st_size/1e6:.1f}MB)")


def cmd_set_status(vid, status):
    items = _load_cands()
    for c in items:
        if c["id"] == vid:
            c["status"] = status
            break
    _save_cands(items)
    print(f"{vid} -> {status}")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        raise SystemExit("pakai: yt_fetch.py search | download <id> | status <id> <st>")
    if sys.argv[1] == "search":
        cmd_search()
    elif sys.argv[1] == "download":
        cmd_download(sys.argv[2])
    elif sys.argv[1] == "status":
        cmd_set_status(sys.argv[2], sys.argv[3])
    else:
        raise SystemExit(f"perintah tak dikenal: {sys.argv[1]}")
