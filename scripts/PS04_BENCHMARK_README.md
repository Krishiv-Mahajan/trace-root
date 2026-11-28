# PS-04 Integrated Benchmark Harness

Reproducible benchmark evaluating the integrated PS-04 API (`GET /api/v1/ps04/dataset` and `POST /api/v1/ps04/analyze`) across all 36 public practice changes in `data/PS04_Before_It_Breaks.xlsx`.

## Prerequisites

1. Start the Rust Core gRPC server:
   ```bash
   cargo run -p wb-core-server
   ```
2. Start the Go Platform API server:
   ```bash
   go run ./cmd/wb --api-port=8080 --health-port=8081 --core-engine-addr=127.0.0.1:50051
   ```
3. Python 3.9+ (uses standard library only; no `pip install` required).

## Usage

```bash
python3 scripts/ps04_benchmark.py \
  --base-url http://localhost:8080 \
  --out-dir out/ps04_benchmark \
  --determinism-runs 3 \
  --determinism-scenarios CH001,CH002,CH009,CH013
```

## Outputs

All outputs are written to `--out-dir` (default `out/ps04_benchmark`, which is gitignored via `/out/`):

- `benchmark_results.json` — Raw API responses, normalized per-scenario comparisons, independent oracle results, aggregate metrics, and determinism results.
- `benchmark_summary.md` — Human-readable Markdown report with metric categories (A/B/C/D), aggregate table, per-scenario table, determinism checks, and discrepancies.
- `benchmark_scenarios.csv` — Spreadsheet-friendly per-scenario metrics.
