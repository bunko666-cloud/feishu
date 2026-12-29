<p align="center">
  <img src="assets/feishu-logo.png" alt="feishu logo" width="180" />
</p>

<h1 align="center">feishu (台灣飛鼠)</h1>

<p align="center">
  <strong>PostgreSQL 19 Pure-Rust Corporate Treasury Engine — 0 OpenSSL, 15 <code>fs_*</code> Functions, <code>i128</code> Fixed-Point Conservation</strong>
</p>

<p align="center">
  <img src="assets/feishu-hero.jpg" alt="Taiwan Giant Flying Squirrel gliding over misty forest" width="100%" />
</p>

## Overview

**feishu (台灣飛鼠)** is #26 in the Taiwan Wildlife PostgreSQL 19 pure-Rust extension family. Built with three crates (`feishu-core`, `feishu-pg`, `feishu-cli`), **0 OpenSSL** dependencies, and exact `i128` 6-decimal fixed-point arithmetic (`SCALE = 1_000_000`), it brings enterprise corporate treasury directly into PostgreSQL 19 SQL:

- **Module 1 — 13-Week Cash Flow & Liquidity**: `fs_cashflow_13w`, `fs_working_capital_ccc`, `fs_liquidity_ratios`
- **Module 2 — Group Cash Pooling & Multilateral Netting**: `fs_cash_pool_zba`, `fs_intercompany_netting`, `fs_notional_pool_interest`
- **Module 3 — Multi-Currency FX Exposure & IFRS 9 Hedge Effectiveness**: `fs_fx_exposure_matrix`, `fs_fx_forward_pv`, `fs_hedge_effectiveness`, `fs_fx_stress_var`
- **Module 4 — Fixed-Income Bonds & Revolving Credit**: `fs_bond_pricing`, `fs_bond_ytm`, `fs_revolver_cost`
- **Module 5 — IFRS 16 Lease Accounting**: `fs_ifrs16_schedule`
- **Version**: `fs_version`

All 15 `fs_*` functions are declared `IMMUTABLE`, `PARALLEL SAFE`, and `STRICT`, raise PostgreSQL SQLSTATE `22023` on invalid parameters, and maintain **15/15 bit-for-bit JSON parity** between PostgreSQL 19.0 and the standalone `feishu` CLI.

## PostgreSQL 19.0 Parallel Benchmark (1-Worker vs 4-Worker)

| Workload | Rows | 1-Worker | 4-Worker | Speedup |
| --- | ---: | ---: | ---: | ---: |
| `fs_cash_pool_zba` | 10,000 groups | 166.29 ms | 43.04 ms | **3.86×** |
| `fs_bond_pricing` | 50,000 bonds | 459.97 ms | 131.69 ms | **3.49×** |
| `fs_ifrs16_schedule` | 10,000 leases | 1,594.40 ms | 369.54 ms | **4.31×** |

![feishu PG19 parallel benchmark](docs/images/feishu-bench-chart.png)

## 4-Extension Single-SQL CTE Closed Loop

`huanghoudiao #18` (budget FX variance) × `shuita #19` (IAS 21 CTA) × `feishu #26` (ZBA sweep, 83.89% multilateral netting compression, notional pool benefit +463,931.51 TWD, IFRS 9 98.04% hedge effectiveness, IFRS 16 zero-residual amortization) × `hufu #20` (hash-chain + post-quantum ML-DSA signature verification `true`).

![feishu 4-extension treasury chain](docs/images/feishu-treasury-chain-chart.png)

## Build & Verify

```bash
RUSTFLAGS="-D warnings" cargo test -p feishu-core -p feishu-cli
RUSTFLAGS="-D warnings" cargo build --release -p feishu-cli
cd crates/feishu-pg && cargo pgrx package --pg-config /usr/lib/postgresql/19/bin/pg_config --out-dir ../../dist/pg19
```

## 0.2.0: unknown JSON keys are rejected

0.1.0 silently ignored JSON keys it did not recognise, so a misspelt optional key fell back to its default without any warning. Starting with 0.2.0, every object inside a JSON argument is checked: an unknown key raises SQLSTATE `22023`, and the message names the key and lists the valid ones:

```text
ERROR:  fs_cash_pool_zba: invalid accounts JSON: unknown field `balanse`, expected one of ...
```

Upgrade with `ALTER EXTENSION feishu UPDATE TO '0.2.0';` (no SQL object changes; only the shared library changes). Before upgrading, make sure existing calls do not pass extra or misspelt keys. The CLI applies the same rule when it reads JSON.

## License

Apache-2.0
