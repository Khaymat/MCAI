# Laporan Model Jadwal Lawan (Leave-One-Match-Out)
- Tanggal: 2026-12-21
- Match dipakai: 9, ronde valid: 149

### Semua ronde (LOO) (n=149 ronde, 963 sampel semua pemain)
| Model | NLL | me Top-1 | me Top-2 | mean P(actual) | All-player Top-1 |
|---|---:|---:|---:|---:|---:|
| B0 (Tracker lama) | - | 28.9% | 51.7% | 0.255 | - |
| B1 (Tracker fix) | - | 29.5% | 45.0% | 0.254 | - |
| B2 (Uniform anti-rematch) | 5.075 | 26.2% | 43.6% | 0.219 | 21.8% |
| M (Model latih) | 2.460 | 48.3% | 69.8% | 0.363 | 49.1% |

### Setelah siklus pertama / seg_round >= 7 (LOO) (n=91 ronde, 548 sampel semua pemain)
| Model | NLL | me Top-1 | me Top-2 | mean P(actual) | All-player Top-1 |
|---|---:|---:|---:|---:|---:|
| B0 (Tracker lama) | - | 27.5% | 54.9% | 0.253 | - |
| B1 (Tracker fix) | - | 30.8% | 48.4% | 0.259 | - |
| B2 (Uniform anti-rematch) | 5.261 | 28.6% | 51.6% | 0.247 | 23.9% |
| M (Model latih) | 2.128 | 53.8% | 79.1% | 0.422 | 54.9% |

## Bobot model (fit seluruh data, lambda=0.1)
| Bucket gap (ronde) | w |
|---|---:|
| 1 | -0.8355 |
| 2 | -1.2727 |
| 3 | -1.0095 |
| 4 | -1.5499 |
| 5 | +0.2266 |
| 6 | +0.6838 |
| 7 | +1.1715 |
| 8+ | +1.5663 |
| never | +1.0194 |

## Sanity check (match1 <-> match2)
- train=match2_pairings.json test=match1_pairings.json: post-cycle-1 M top1=60.0% vs B0=30.0% (mean P M=0.528 vs B0=0.219)
- train=match1_pairings.json test=match2_pairings.json: post-cycle-1 M top1=57.1% vs B0=28.6% (mean P M=0.595 vs B0=0.305)

## Ringkasan data per match
| Match | Sumber | Ronde valid | Skip '?' | Skip non-PM |
|---|---|---:|---:|---:|
| match1_pairings.json | manual | 17 | 0 | 0 |
| match2_pairings.json | manual | 21 | 0 | 0 |
| geWF-PtivnM | youtube | 12 | 2 | 3 |
| KDdyxuFotyE | youtube | 17 | 0 | 6 |
| R3nSOGf0_no | youtube | 18 | 0 | 1 |
| vO9_XG5shPQ | youtube | 12 | 2 | 0 |
| XepU28jbXs8 | youtube | 19 | 0 | 0 |
| YDhzMYPaFbc | youtube | 17 | 1 | 0 |
| Z7e5FV1X-fM | youtube | 16 | 2 | 1 |
