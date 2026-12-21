"""Render satu frame daftar pemain terkalibrasi + label ID + legenda glyph terdaftar."""
import json
import sys
from pathlib import Path
import cv2
import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import frames as FR
import pipeline as P
import vision as V


def grab_frame_at(video, calib, target_t):
    cw, ch, cx, cy = calib["crop"]
    wp, hp = int(calib["wp"]), int(calib["hp"])
    dx, dy = int(calib["dx"]), int(calib["dy"])
    import subprocess
    vf = f"crop={cw}:{ch}:{cx}:{cy},scale={wp}:{hp}:flags=area"
    raw = subprocess.check_output([
        FR.FF, "-v", "error", "-ss", str(target_t), "-i", str(video),
        "-vf", vf, "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "bgr24", "-",
    ])
    src = np.frombuffer(raw, np.uint8).reshape(hp, wp, 3)
    canvas = np.zeros((1080, 2400, 3), np.uint8)
    ox = (2400 - wp) + dx
    oy = dy
    xd0, xd1 = max(0, ox), min(2400, ox + wp)
    yd0, yd1 = max(0, oy), min(1080, oy + hp)
    canvas[yd0:yd1, xd0:xd1] = src[yd0 - oy:yd1 - oy, xd0 - ox:xd1 - ox]
    return canvas


def main():
    npz_path, video, calib_path, ev_idx, out_png = sys.argv[1:6]
    ev_idx = int(ev_idx)
    calib = json.loads(Path(calib_path).read_text(encoding="utf-8"))
    F = P.load(npz_path)
    tm, kslot, reg_t = P.register(F, gmax_hi=235, stable_min=0.80)
    names = [f"P{i}" for i in range(8)]
    names[kslot] = "Khay"
    evs = [e for e in P.detect_events(F, tm, names, kslot) if e["type"] == "PvP"]
    e = evs[ev_idx]
    t = min(len(F["gl"]) - 1, e["t0"] + 3)

    frame = grab_frame_at(video, calib, t)
    panel = frame[:880, 1840:2400].copy()
    mir = F["mirror"][t] >= P.MIRROR_PURPLE_MIN
    mir[F["khay"][t]] = False
    n_pairs = len(e["pairs"])
    mir[:2 * n_pairs] |= F["barx"][t][:2 * n_pairs] < 0
    ids, sc = P.identify_rows(F, t, tm, True, kslot, mir)

    for i in range(8):
        cy = V.ROW_C[i]
        tag = ("M:" if mir[i] else "") + f"{names[ids[i]]} ({sc[i]:.2f})"
        cv2.putText(panel, tag, (8, cy - 12), cv2.FONT_HERSHEY_SIMPLEX, 0.55, (0, 0, 0), 3)
        cv2.putText(panel, tag, (8, cy - 12), cv2.FONT_HERSHEY_SIMPLEX, 0.55, (0, 255, 255) if i < 2 * n_pairs else (180, 220, 255), 1)
        if i % 2 == 0 and i < 2 * n_pairs:
            cv2.line(panel, (0, cy + 45), (560, cy + 45), (0, 200, 0), 1)

    # Panel legenda berisi glyph 8 nama terdaftar
    leg = np.zeros((880, 280, 3), np.uint8)
    cv2.putText(leg, f"ev={ev_idx+1} t={t}s reg={reg_t}s", (8, 28), cv2.FONT_HERSHEY_SIMPLEX, 0.55, (255, 255, 255), 1)
    for i in range(8):
        y0 = 60 + i * 95
        cv2.putText(leg, names[i], (10, y0 + 20), cv2.FONT_HERSHEY_SIMPLEX, 0.6, (255, 255, 0) if i == kslot else (220, 220, 220), 1)
        g = np.clip(tm[i] * 255, 0, 255).astype(np.uint8)
        g3 = cv2.cvtColor(g, cv2.COLOR_GRAY2BGR)
        leg[y0 + 30:y0 + 64, 10:170] = g3
    pairs_txt = " | ".join(f"{a}-{b}" for a, b in e["pairs"])
    cv2.putText(leg, f"votes {e['votes']}/{e['frames']}", (8, 840), cv2.FONT_HERSHEY_SIMPLEX, 0.5, (150, 255, 150), 1)
    out = np.hstack([panel, leg])
    cv2.putText(out, pairs_txt[:95], (8, 870), cv2.FONT_HERSHEY_SIMPLEX, 0.48, (255, 255, 255), 1)
    Path(out_png).parent.mkdir(parents=True, exist_ok=True)
    cv2.imwrite(str(out_png), out)
    print(f"wrote {out_png} ev={ev_idx+1} t={t} pairs={e['pairs']}")


if __name__ == "__main__":
    main()
