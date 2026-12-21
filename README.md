# MCAI: Magic Chess Go Go Next Opponent Predictor (Android + Rust)

MCAI is an Android overlay and match tracker for **Magic Chess Go Go (MCGG)** that predicts your most likely next PvP opponent using screen capture (`MediaProjection`), a zero-dependency **Rust** computer vision core over JNI, and a probabilistic schedule model trained on real matches.

Instead of reading game memory or modifying APKs, MCAI captures one frame per second from the screen, tracks round-by-round pairings from the right-hand player list, and renders the top three candidates inside a compact, draggable floating HUD.

- **Platform:** Android 8.0+ (API 26+, tested on RMX3363 2400x1080, Android 14+ `MediaProjection` compliant)
- **Core engine:** Zero-dependency Rust (`cdylib`, `arm64-v8a` and `armeabi-v7a`) with Kotlin fallback
- **Release APK size:** 808 KB (R8 minified, resource-shrunk, V2 signed)
- **Training & evaluation pipeline:** Python (OpenCV, NumPy, SciPy, yt-dlp, FFmpeg)

## Table of Contents

- [Features](#features)
- [Measured Accuracy Benchmarks](#measured-accuracy-benchmarks)
- [Does Magic Chess Go Go Use Bitwise XOR Pairing?](#does-magic-chess-go-go-use-bitwise-xor-pairing)
- [How It Works](#how-it-works)
- [Project Structure](#project-structure)
- [How to Use the Android App](#how-to-use-the-android-app)
- [Build From Source](#build-from-source)
- [Python Research and Training Pipeline](#python-research-and-training-pipeline)
- [Limitations and Disclaimer](#limitations-and-disclaimer)

## Features

- **Real-time MCGG opponent prediction:** Tracks who has played whom across eliminations and cycles, then computes marginal probabilities for your next opponent over all valid perfect matchings.
- **Zero-dependency Rust JNI core:** Processes only the active player-list strip (`560x1080`) and top round strip (`500x90`), keeping the frame buffer around 2.6 MB instead of 10.4 MB in the Java heap. Reads `ImageReader`'s direct `ByteBuffer` without extra Java allocations.
- **Template matching instead of OCR:** Registers the 8 player name glyphs directly during stage I-1 so usernames with symbols, CJK characters, or custom fonts stay recognizable.
- **Compact, draggable, collapsible overlay:** Starts near the top edge clear of the left synergy column. Drag anywhere to reposition (saved via `SharedPreferences`), or tap once to collapse into a single `162x28 dp` strip (`MCAI #1 <opponent> XX%`). Expanded panel (`204x116 dp`) highlights rank `#1` in amber and `#2/#3` in green.
- **Autonomous match recording:** Optionally encodes a 1 fps H.264 `.mp4` (`Movies/NextOpp/mcgg_*.mp4`) and exports structured round JSON (`Android/data/com.mcai.nextopp/files/matches/match_*.json`) from the same single `VirtualDisplay` required on Android 14+.
- **Monster round detection:** Reads the top round label to identify `X-3` monster rounds (stage II+) with a 3-second debounce.
- **Physical screen sizing:** Queries `maximumWindowMetrics` (API 30+) / `getRealMetrics` (API 26-29) so the capture buffer matches the real landscape panel without black-bar letterboxing.

## Measured Accuracy Benchmarks

The schedule model `M` is an exponential family over perfect matchings:

$$P(M) \propto \exp\left(\sum_{e \in M} w \cdot \phi(e)\right)$$

where $\phi(e)$ is a 9-bucket one-hot vector encoding how many rounds ago pair $e$ last met (`1, 2, 3, 4, 5, 6, 7, 8+, never`), fit with L-BFGS-B (`lambda = 0.1`).

### Leave-One-Match-Out Evaluation (9 Matches, 149 Valid Rounds)

Dataset: 2 manually verified local recordings (`match1_pairings.json`, `match2_pairings.json`) plus 7 recent YouTube matches uploaded 2026-12-14 to 2026-12-20 (`data/yt/*_events.json`). Full report: [`data/yt/report.md`](data/yt/report.md).

**All rounds (`n = 149`, 963 all-player samples):**

| Model | NLL | My Top-1 | My Top-2 | Mean P(actual) | All-player Top-1 |
|---|---:|---:|---:|---:|---:|
| B0 (previous `Tracker`) | - | 28.9% | 51.7% | 0.255 | - |
| B1 (first-round rematch fix) | - | 29.5% | 45.0% | 0.254 | - |
| B2 (uniform anti-rematch) | 5.075 | 26.2% | 43.6% | 0.219 | 21.8% |
| **M (trained model)** | **2.460** | **48.3%** | **69.8%** | **0.363** | **49.1%** |

**After cycle 1 (`seg_round >= 7`, `n = 91`, 548 all-player samples):**

| Model | NLL | My Top-1 | My Top-2 | Mean P(actual) | All-player Top-1 |
|---|---:|---:|---:|---:|---:|
| B0 (previous `Tracker`) | - | 27.5% | 54.9% | 0.253 | - |
| B1 (first-round rematch fix) | - | 30.8% | 48.4% | 0.259 | - |
| B2 (uniform anti-rematch) | 5.261 | 28.6% | 51.6% | 0.247 | 23.9% |
| **M (trained model)** | **2.128** | **53.8%** | **79.1%** | **0.422** | **54.9%** |

**Learned weights (`prototype/schedule_params.json`, `lambda = 0.1`):**

| Rounds since last met | Weight | Effect |
|---|---:|---|
| 1 | -0.8355 | Penalized |
| 2 | -1.2727 | Penalized |
| 3 | -1.0095 | Penalized |
| 4 | -1.5499 | Strongly penalized |
| 5 | +0.2266 | Transition |
| 6 | +0.6838 | Favored |
| 7 | +1.1715 | Strongly favored |
| 8+ | +1.5663 | Most favored |
| Never met | +1.0194 | Strongly favored |

During the first 6 to 7 rounds of a match, no prior history exists so early probabilities remain close to uniform (~14% to 20%). Predictions sharpen once cycle 1 completes.

### Held-Out YouTube Test (`jBY2IC1aDiw`)

Evaluated on an unseen match (Bass Klemens, 2026-12-16, 1253 s):

- **Python out-of-sample (13 valid rounds):** Overall Top-1 38.5% (B0: 7.7%), Top-2 61.5% (B0: 15.4%). After cycle 1 (`n = 6`): Top-1 66.7% (B0: 16.7%), Top-2 83.3%.
- **Android Kotlin `ReplayTest` (16 detected PvP rounds, 1253 frames):** Average engine latency **15 ms/frame** (max 108 ms). Overall Top-1 **8/16 (50.0%)**, Top-2 **12/16 (75.0%)**. After cycle 1 (`n = 9`): Top-1 **7/9 (77.8%)**, Top-2 **8/9 (88.9%)**.

Both the Rust implementation and the Kotlin fallback pass strict parity tests against [`schedule_parity.json`](android/app/src/test/resources/schedule_parity.json) (`maxDiff = 4.97e-11`).

## Does Magic Chess Go Go Use Bitwise XOR Pairing?

A common theory is that 8-player matchmaking uses `opponent(i, r) = i ^ r` after a single random shuffle. We tested that hypothesis directly against the two manually verified matches:

- **`match1` cycle 1:** Not XOR-consistent. 8 of 21 round-pairs fail the two-4-cycles requirement, and cycle 2 shares 0 identical matchings with cycle 1.
- **`match2` cycle 1:** Not XOR-consistent. 14 of 21 round-pairs fail the two-4-cycles requirement, cycle 2 is also not XOR-consistent, and cycle 2 shares 0 identical matchings with cycle 1.

The observed pairing data behaves like a dynamic probabilistic scheduler that suppresses recent rematches rather than a static XOR round-robin table.

## How It Works

```text
Android Screen (2400x1080 landscape)
   |
   v
MediaProjection -> single VirtualDisplay -> ImageReader (RGBA_8888, 1 fps)
   |                                            |
   | (direct ByteBuffer, zero-copy)             +--> ScreenRecorder (H.264 MP4)
   v
libnextopp_core.so (Rust, arm64-v8a / armeabi-v7a)
   |-- color.rs     OpenCV-compatible 8-bit HSV / grayscale
   |-- vision.rs    Active strips only (list + top), NCC template matching
   |-- toppanel.rs  Stage II+ "X-3" monster round detector
   |-- hungarian.rs Rectangular max-weight assignment
   |-- schedule.rs  Exponential-family marginal probabilities
   +-- engine.rs    Lobby registration, PvP run voting, JSON status output
   |
   v
OverlayView (draggable, collapsible HUD) + Logger (SQLite + JSON export)
```

## Project Structure

```text
MCAI/
├── android/                  # Android app (Kotlin shell, Gradle, R8 release)
│   └── app/src/main/
│       ├── java/com/mcai/nextopp/
│       │   ├── MainActivity.kt      # Permission & recording UI
│       │   ├── CaptureService.kt    # MediaProjection + VirtualDisplay service
│       │   ├── OverlayView.kt       # Draggable, tap-to-collapse HUD
│       │   ├── ScreenRecorder.kt    # 1 fps H.264 MP4 recorder
│       │   ├── Logger.kt            # SQLite history + JSON exporter
│       │   └── core/                # NativeCore JNI wrapper + Kotlin fallback
│       └── jniLibs/                 # Compiled libnextopp_core.so (ARM64 + ARMv7)
├── rust-core/                # Zero-dependency Rust core (cdylib + unit tests)
│   └── src/
│       ├── color.rs
│       ├── vision.rs
│       ├── toppanel.rs
│       ├── hungarian.rs
│       ├── schedule.rs
│       ├── engine.rs
│       ├── jni.rs
│       └── lib.rs
├── prototype/                # Python vision prototype, YouTube fetcher, trainer
│   ├── calibrate.py
│   ├── extract.py
│   ├── yt_fetch.py
│   ├── yt_events.py
│   ├── yt_check.py
│   ├── schedule_model.py
│   ├── schedule_params.json
│   └── README.md
└── data/
    ├── match1_pairings.json  # Manually verified pairing ground truth
    ├── match2_pairings.json
    └── yt/                   # Candidate list, calibration JSONs, events, report.md
```

## How to Use the Android App

1. Install the signed APK on an Android 8.0+ phone (ARM64 or ARMv7).
2. Open **MCAI**, grant **Display over other apps** permission (and notifications on Android 13+).
3. Keep **"Rekam layar & data match (.mp4 + .json)"** switched on if you want autonomous match recordings for future model training.
4. Tap **Mulai MCAI** and approve the Android screen capture prompt.
5. Launch **Magic Chess Go Go** in landscape mode.
6. During **stage I-1** (when the board loads and all 8 players appear in the right-hand list with 100 HP green bars, not during commander ban/pick), keep the player list visible for about **5 seconds** so MCAI registers all 8 names automatically.
7. Drag the HUD anywhere you like, or tap it once to collapse into a single top strip.

## Build From Source

### 1. Build the Rust core (optional, prebuilt `.so` files are included)

Install Rust Android targets and update the NDK linker paths in `rust-core/.cargo/config.toml` to match your local Android NDK:

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi
cd rust-core
cargo test
cargo build --release --target aarch64-linux-android
cargo build --release --target armv7-linux-androideabi
```

Copy both `libnextopp_core.so` outputs into `android/app/src/main/jniLibs/arm64-v8a/` and `android/app/src/main/jniLibs/armeabi-v7a/`.

### 2. Run Kotlin tests and build the release APK

Generate your own signing keystore (do not commit it):

```bash
keytool -genkeypair -v -keystore android/app/release.keystore -alias nextopp \
  -keyalg RSA -keysize 2048 -validity 10000
```

Set `KEYSTORE_PASS`, `KEY_ALIAS`, and `KEY_PASS` environment variables, then run Gradle:

```bash
gradle -p android :app:testDebugUnitTest :app:assembleRelease
```

The signed, R8-shrunk APK is written to `android/app/build/outputs/apk/release/app-release.apk`.

## Python Research and Training Pipeline

Requirements: Python 3.11+, `numpy`, `opencv-python`, `scipy`, `yt-dlp`, and `ffmpeg` (update `FF` / `FF_DIR` paths in `prototype/` if installed elsewhere).

```bash
cd prototype
python yt_fetch.py search                                      # Find recent 7-day gameplay videos
python yt_fetch.py download <video_id>                         # Download video-only stream
python calibrate.py <video> <calib.json> [--debug out.png]     # Auto-detect crop, scale, and dx/dy
python extract.py <video> <out.npz> <calib.json>               # Stream 1 fps vision features
python yt_events.py <npz> <events.json> --source <url> --gap-thr 220
python yt_check.py <npz> <video> <calib.json> <ev_idx> <out.png>
python schedule_model.py                                       # LOO eval + refit weights
```

`schedule_model.py` updates `prototype/schedule_params.json`, `data/yt/report.md`, and `android/app/src/test/resources/schedule_parity.json`.

## Limitations and Disclaimer

- **Sample size:** Current weights are trained on 9 matches (149 valid rounds). More recorded matches across patches and seasons will tighten accuracy further.
- **Screen layout:** Coordinate anchors target a 2400x1080 landscape canvas (right-aligned player list). Devices with unusual aspect ratios, cutouts, or major game UI updates may require recalibration.
- **Vision noise:** Low-resolution or heavily compressed streams (and purple VFX behind row 7) can occasionally trigger `?` rows or false `Mirror` flags; invalid non-perfect-matching rounds are skipped during training and observation.
- **Independent tool notice:** MCAI is an unofficial personal research project and is not affiliated with or endorsed by Moonton. It uses standard Android screen capture only and does not inspect or alter game memory, files, or network traffic. Check your game's Terms of Service before using any third-party overlay on live accounts.
