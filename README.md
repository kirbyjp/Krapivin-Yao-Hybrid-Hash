# Krapivin-Yao-Hybrid-Hash

**Breaking the 40-Year "Linear Wall" with Hardware-Aware Self-Healing**

> **Read the Full Paper:** [`theory/rtoa-theory.md`](https://github.com/kirbyjp/Krapivin-Yao-Hybrid-Hash/blob/main/theory/rtoa-theory.md)

**Repatriatory Tiered Open Addressing (RTOA)** pairs a 64-byte L1 cache-line **Locality Tier ($T_1$)** and real-time **Economic Repatriation** with a constant-time **Stability Tier ($T_2$)** backed by [`opthash-rs`](https://github.com/aaron-ang/opthash-rs) (`ElasticHashMap` / `FunnelHashMap`). In isolated single-core Rust/WASM (`+simd128`) benchmarks at $\alpha = 0.95$ load ($2^{17}$ and $2^{20}$ slots), RTOA cuts median lookup latency by **$58\%\text{–}64\%$** ($134\text{–}208\,\text{ns} \rightarrow 52\text{–}84\,\text{ns}$) and P99 tail latency by **$42\%\text{–}63\%$** over standalone `opthash-rs`.

* **Raw JSON Telemetry:** [`results/`](results/)
* **Rust/WASM Engine & Browser Harness:** [`src/`](src/)

## Run Offline
Download or open [`src/hybrid_hash_v0.22.html`](src/hybrid_hash_v0.22.html) directly in any modern browser—the compiled `+simd128` WASM engine is already embedded, requiring no web server, toolchain, or edits. *(To rebuild the WASM payload after modifying `src/lib.rs`, grab `wasm_base64.txt` from the latest green **Actions** artifact.)*

## Acknowledgements & Prior Work
* **Theory:** Yao, A. C. (1985), *Uniform Hashing Is Optimal*; Farach-Colton, M., Krapivin, A., & Kuszmaul, W. (2025), *Optimal Bounds for Open Addressing Without Reordering* ([`arXiv:2501.02305`](https://arxiv.org/abs/2501.02305)).
* **Tier-2 SIMD Engines:** [`opthash-rs`](https://github.com/aaron-ang/opthash-rs) authored by **Aaron Ang** (used for `PURE_ELASTIC`, `PURE_FUNNEL`, `HYBRID_ELASTIC`, and `HYBRID_FUNNEL`), benchmarked alongside Rust `std::collections::HashMap`.
* **Precursor Lineage:** [`SVET`](https://github.com/kirbyjp/SVET) & [`SVET-Prime-Proofline`](https://github.com/kirbyjp/SVET-Prime-Proofline).
