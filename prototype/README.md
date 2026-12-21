# Prototipe "lawan berikutnya" Magic Chess Go Go (offline, Python)

Memproses rekaman layar -> membaca daftar pemain di kanan -> mencatat pairing tiap ronde ->
memprediksi lawan Khay di ronde PvP berikutnya -> menyimpan ke SQLite.

    python extract.py ../rekaman/videomc.mp4 fitur.npz     # ~10-15 menit, butuh RAM bebas ~2 GB
    python run.py fitur.npz --db riwayat.db                # tabel prediksi + akurasi
    python evaluate.py fitur.npz ../data/match1_pairings.json   # bandingkan pairing dgn data manual

Hasil terukur (2 rekaman): pairing terbaca benar 17/17 (match 1) dan 20/21 (match 2; 1 ronde akhir tidak terdeteksi).
Akurasi tebakan top-1 24% / 20% (top-3: 65% / 60%): jadwal acak, jadi batas teoretis rendah di awal siklus
(1/7 -> 1.0 di ronde ke-7 satu siklus). Model kecil/LLM tidak diperlukan; yang "belajar" adalah log SQLite.

Ronde monster dibaca dari label panel atas (toppanel.py, angka '3' pada babak II+): 3/3 (match 1) dan 4/4 (match 2)
terdeteksi, template dilatih hanya dari match 1. Ronde I-1 (monster babak I) belum dibaca dari panel.

Catatan: ekstraksi video lokal masih lambat (~10-15 menit), duel akhir 2 pemain tidak tercatat sebagai event (lawannya pasti). Aplikasi Android (Kotlin) sudah memakai bobot `schedule_params.json` (`ScheduleModel.kt` + `Tracker.kt`).

### Alur data YouTube & pelatihan model jadwal

    python yt_fetch.py search                                      # cari video 7 hari terakhir -> data/yt/candidates.json
    python yt_fetch.py download <id>                               # unduh video-only (hapus mp4 setelah ekstraksi)
    python calibrate.py <video> <calib.json> [--debug out.png]     # kalibrasi crop/skala/offset daftar pemain
    python extract.py <video> <out.npz> <calib.json>               # ekstraksi streaming tanpa chunk RAM
    python yt_events.py <npz> <events.json> --source <url> --gap-thr 220
    python yt_check.py <npz> <video> <calib.json> <ev_idx> <out.png>
    python schedule_model.py                                       # LOO eval + fit -> schedule_params.json, report.md, schedule_parity.json

Hasil model jadwal (`schedule_model.py`, leave-one-match-out pada 9 match / 149 ronde valid: 2 manual + 7 YouTube 2026-12-14..20):
- Semua ronde (n=149): top-1 `me` B0=28.9%, B1=29.5%, B2=26.2%, **M=48.3%** (top-2: 69.8%, mean P(actual): 0.363 vs B0 0.255).
- Setelah siklus 1 / seg_round >= 7 (n=91): top-1 `me` B0=27.5%, B1=30.8%, B2=28.6%, **M=53.8%** (top-2: 79.1%, mean P(actual): 0.422 vs B0 0.253, NLL: 2.128 vs B2 5.261).
- Uji hipotesis XOR (`i ^ r`) pada `match1` & `match2`: tidak konsisten (8/21 dan 14/21 pasang ronde siklus 1 gagal uji dua 4-siklus; siklus 2 tidak identik dengan siklus 1).
