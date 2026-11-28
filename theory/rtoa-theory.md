---
title: "Repatriatory Tiered Open Addressing (RTOA): A Hierarchy-Aware Extension to Optimal Open Addressing"
authors:
  - "J. Kirby"
date: "2025–2026"
subject: "Data Structures and Algorithms (cs.DS); Hardware Architecture (cs.AR)"
keywords:
  - "Open Addressing"
  - "Hash Tables"
  - "Cache Locality"
  - "Tiered Storage"
  - "Self-Healing Data Structures"
  - "Memory Fragmentation"
---

# Repatriatory Tiered Open Addressing (RTOA): A Hierarchy-Aware Extension to Optimal Open Addressing

## 1. Abstract
We present **Repatriatory Tiered Open Addressing (RTOA)**, a hierarchy-aware, self-healing open-addressing architecture designed to reconcile asymptotic probe bounds with physical CPU cache-line latency. While foundational work by **Yao (1985)** and recent tight bounds by **Farach-Colton, Krapivin, & Kuszmaul (2025)** establish optimal $O(1)$ expected search complexity for open addressing without reordering, those models assume uniform memory access costs across the address space. RTOA operates in a strictly more expressive model class by accounting for non-uniform microarchitectural latency ($C_{\text{remote}} \gg C_{\text{local}}$ across 64-byte L1 cache lines) and permitting **Economic Repatriation**—a bounded post-insertion migration mechanism triggered during deletions. By pairing a 64-byte L1 **Locality Tier ($T_1$)** with a constant-time **Stability Tier ($T_2$)** backed by `opthash-rs` (`ElasticHashMap` / `FunnelHashMap`) or `hashbrown`, compiled Rust/WASM (`+simd128`) benchmarks at $\alpha = 0.95\text{–}0.97$ load demonstrate **$60\%\text{–}77\%$ median latency reductions** and **$43\%\text{–}54\%$ P99 tail reductions** over standalone `opthash-rs`. Under 8-worker shared-L3 contention ($2^{17}$ slots), RTOA outperforms standalone `hashbrown` Swiss Tables by **$50.0\%\text{–}54.7\%$ on median** and **$19.3\%\text{–}29.9\%$ on P99**; under isolated single-core DRAM stress ($2^{21}$ slots, $\alpha = 0.97$, $25{,}000$ churns/batch), baseline RTOA matches `hashbrown` on median ($0.076\,\mu\text{s}$) while cutting P99 tail latency by **$10.31\%$** ($0.174\,\mu\text{s}$ vs. $0.194\,\mu\text{s}$) without doubling its primary slot array.

---

## 2. Model Boundaries and Theoretical Positioning
RTOA is a hierarchy-aware generalization of open addressing that relaxes the strict **"No Reordering"** constraint in exchange for physical cache-line locality.

**Why Relaxing "No Reordering" Matters:** Static non-reordering bounds (Farach-Colton, Krapivin, & Kuszmaul, 2025) prove the theoretical probe-count floor when keys can never move after insertion. In physical CPUs, however, probe *count* is not the sole determinant of wall-clock latency: a single probe that crosses out of an L1 cache line into L3 or DRAM costs an order of magnitude more cycles than multiple sequential comparisons inside a single 64-byte cache line. Furthermore, under write-and-expire churn, non-reordering schemes cannot exploit freed primary slots, gradually stranding hot keys in colder memory regions.

**Model Distinction:** RTOA does not attempt to contradict or beat the asymptotic lower bounds for static open addressing. Instead, it turns that static $O(1)$ structure into a **Stability Tier ($T_2$) safety net**, while placing a strictly bounded, self-healing **Locality Tier ($T_1$, $\beta = 64$ bytes)** in front to absorb $\sim 80\%\text{–}87\%$ of active traffic locally and continuously repair churn-induced fragmentation.

---

## 3. The Formal Model

### 3.1 Hierarchical Memory Cost Function
We model a memory hierarchy $M$ with non-uniform access costs $C(s)$ fetched in contiguous cache lines of width $\beta$ (64 bytes on modern x86/ARM architectures):

$$C(s) = \begin{cases} 
C_{\text{local}} & \text{if } s \in \text{L1/L2 cache line} \\
C_{\text{remote}} & \text{if } s \notin \text{L1/L2 cache line} 
\end{cases}$$

where $C_{\text{remote}} \gg C_{\text{local}}$.

### 3.2 Why Cache-Line Boundaries Dominate Probe Count
In a contiguous primary array of 4-byte (`u32`) keys, $\beta = 64$ bytes accommodates **16 adjacent key slots** within one hardware cache-line fetch (`slot >> 4`). A linear scan of $\omega \in [2, 16]$ slots starting within a cache line typically triggers at most one cache-line fill ($C_{\text{local}}$). By contrast, standalone open-addressed schemes optimized purely for worst-case probe bounds or power-of-two level hops traverse disjoint buckets across memory, incurring $C_{\text{remote}}$ fetches once tables exceed L2/L3 cache capacity—even when their asymptotic probe count remains $O(1)$.

### 3.3 Assumptions Summary

| Assumption | Justification |
| :--- | :--- |
| **Uniform Hashing** | Standard requirement in open-addressing literature for $O(1)$ expected probe cost. |
| **Fixed Cache-Line Width ($\beta$)** | Hardware constant (64 bytes = 16 `u32` slots in Tier-1 `lot`). |
| **Tier-2 $O(1)$ Guarantee** | Provided by static/SIMD-accelerated backing engines (`opthash-rs` Elastic/Funnel or `hashbrown` Swiss Tables). |
| **Bounded Repatriation Cost** | Promotion involves a single $T_1$ write and $T_2$ removal ($C_{\text{move}}$), bounded per vacuum pass. |

---

## 4. Economic Repatriation and Entropy

### 4.1 The Repatriation Rule
Let $H \in T_1$ be a vacated slot and $V \subset T_2$ be the set of keys residing in the stability tier. Each key $k \in V$ tracks a miss-access counter (`hot`). Migration $k \in V \to H$ occurs when $H$ lies within the **Hardware Proximity Window** $W_k$ (bounded by $\omega \in [\omega_{\min}, \omega_{\max}]$, with $\omega_{\max} \le 16$ slots $= \beta$ bytes) and the accumulated access frequency satisfies the **Economic Condition**:

$$C_{\text{move}} < \sum_{t=1}^{\infty} P(\text{lookup}_t) \cdot (C_{T_2} - C_{T_1})$$

In practice, enforcing a hotness threshold ($\text{hot} \ge 4$) filters transient single-use keys and guarantees that repatriation writes are amortized strictly across repeatedly accessed keys, keeping expected repatriation overhead $O(1)$ per churn cycle.

### 4.2 Tier-2 Entropy Behavior
Static open-addressed tables accumulate spatial entropy under sustained deletions. In RTOA, because repatriation selectively pulls high-frequency keys from $T_2$ back into newly vacated $T_1$ windows, $T_2$ entropy does not grow unboundedly for the active working set. The two-tier boundary acts as a continuous compaction filter that drains hot spillover out of $T_2$ and restores L1 spatial locality.

### 4.3 Empirical Verification of Adaptive Window Volatility
Under $95\%\text{–}97\%$ saturation ($\alpha = 0.95\text{–}0.97$), the **Adaptive-AIMD** window controller ($\omega \leftarrow \max(\omega_{\min}, \omega - 1)$ on shallow $T_1$ hits of depth $\le 2$; $\omega \leftarrow \min(\omega_{\max}, \omega + 1)$ otherwise) converges rapidly to a narrow equilibrium window ($\bar{\omega} \approx 2.17\text{–}2.39$ slots). Because $\bar{\omega}$ remains well below the 16-slot cache-line threshold, single-core timing variance stays tightly bounded ($\text{StdDev} \approx 0.017\text{–}0.046\,\mu\text{s}$ across $50{,}000$-op batches) while keeping Tier-1 cache-line crossings to $4.11\text{–}17.58$ per $1{,}000$ probes.

### 4.4 Integer Purity, Bitmask Indexing & Elimination of Implementation Taxes
To ensure benchmark comparisons reflect genuine memory-hierarchy mechanics rather than compiler or arithmetic artifacts, RTOA enforces strict integer purity and register discipline in its compiled Rust/WASM core ([`src/lib.rs`](https://github.com/kirbyjp/Krapivin-Yao-Hybrid-Hash/tree/main/src)):

1. **Bitmask Indexing over Runtime Modulo (`& (N - 1)` vs. `% N`):** Early `v0.23` iterations executed two 64-bit runtime `% size` integer divisions per lookup in `T_1`, whereas `hashbrown` and `RobinHoodMap` used single-cycle power-of-two bitmasks. Specializing power-of-two table sizes with `& mask` eliminated this artificial division penalty.
2. **ALU/FPU Isolation:** Computing an unused `f64` average-depth ratio inside `AIMD` mode previously forced integer-to-float conversions on every lookup. Restricting `avg_depth` evaluation exclusively to the `AVG_DEPTH` policy keeps the `AIMD` hot path purely in the integer ALU.
3. **Register Hoisting:** Hoisting probe counters, window state, and checksum accumulators into WASM local variables during each timed batch prevents repeated linear-memory load/store stalls—cutting median RTOA lookup latency by **$\sim 32\%\text{–}36\%$** (`90–96 ns` $\rightarrow$ `58–64 ns` in 8-worker `PERF`) while leaving `avgWindow`, `crossingsPer1k`, `avgT2Size`, `healed`, and 64-bit `checksum` **bit-for-bit invariant**.

##### 4.5 Production Directives for Adaptive Engine Optimization

Empirical telemetry across high-saturation and negative-lookup gauntlets highlights three critical microarchitectural directives required to ensure RTOA dynamically adapts across all operational regimes:

| Traffic Regime | Metric / Trigger | AIMD Controller Action | Engine Mechanism | Microarchitectural Impact |
| :--- | :--- | :--- | :--- | :--- |
| **Pareto / Access Skew**<br>(High $$T_1$$ Hit Ratio) | Dominant hits in $$T_1$$; low $$T_2$$ crossing rate | **Additive Increase**<br>(Expands window to $$W_{\text{max}}$$) | Economic Repatriation promotes high-frequency keys into 64-byte $$T_1$$ L1 cache lines. | **~46 ns** median L1 hit latency (#1 speed floor) |
| **Negative-Lookup DDoS**<br>(High $$T_1$$ Miss Ratio) | $$T_2$$ crossings $> 200$ per 1k probes; high query miss rate | **Multiplicative Decrease**<br>(Collapses window to $$W \to 0$$) | Bypasses $$T_1$$ linear scan tax entirely; delegates 100% of probes to $$T_2$$ SIMD control-byte bitmasks. | **~76–184 ns** single-pass SIMD fast-fail (matches SwissTable) |

#### 1. Active Miss-Ratio AIMD Feedback (Window Collapse)
* **Problem**: Under uniform negative-lookup floods (high `MISS_RATIO` without access skew), $T_1$ maintains a wide search window ($W_{max} = 16$) [1, 2]. Non-existent key probes scan up to 16 slots in $T_1$ before dropping into $T_2$, creating a two-tier search penalty (122–346 ns vs. SwissTable's 76 ns single-pass SIMD rejection).
* **Implementation Directive**: Monitor $T_2$ crossings (`crossingsPer1k > 200`) or consecutive $T_1$ misses. When miss rates cross a threshold, trigger a **Multiplicative Decrease** in the AIMD controller to collapse $WINDOW_{MAX} \to 0$.
* **Result**: Instantly morphs RTOA into pure SwissTable SIMD pass-through mode during DDoS attacks, eliminating $T_1$ probing overhead. When $T_1$ hit ratios recover, execute Additive Increase to expand $WINDOW$ back out to capture Zipf access skews.

#### 2. $T_1$ Control-Byte Fingerprinting (H2 SIMD Filtering)
* **Problem**: Unfiltered $T_1$ linear probes execute full key comparisons across cache lines during missing queries.
* **Implementation Directive**: Store 1-byte hash fingerprints ($H_2$) or 7-bit metadata control bytes directly inside the 64-byte $T_1$ cache line [3, 4].
* **Result**: Enables $T_1$ to perform 1-cycle SIMD fast-fail checks on non-existent keys inside L1, eliminating multi-slot linear probe overhead prior to $T_2$ fallback.

#### 3. Frequency-Filtered Promotion (`PROMOTE_HOT`)
* **Problem**: Transient single-pass queries or churn noise can prematurely trigger promotion into $T_1$, evicting established hot "elephant" keys.
* **Implementation Directive**: Enforce a frequency filter or hit counter threshold (`PROMOTE_HOT >= 4`) before $T_2$ entries earn promotion into $T_1$ vacancies [1].
* **Result**: Ensures $T_1$ cache lines remain saturated strictly with high-frequency Zipf/Pareto entries, insulating the L1 locality tier against transient churn.

---

## 5. Complexity and Claims

**Claim 1 (Search Complexity).** The expected search cost $E[S]$ is $O(1)$ for all load factors $\alpha < 1$.  
*Proof Sketch:* $T_2$ lookup is $O(1)$ (Farach-Colton, Krapivin, & Kuszmaul, 2025; `hashbrown` expected $O(1)$). $T_1$ search is strictly bounded by the constant $\omega_{\max} \le 16$. A bounded check followed by an $O(1)$ fallback preserves $O(1)$ expected complexity independent of $N$.

**Claim 2 (Worst-Case Stability).** Economic Repatriation does not degrade worst-case lookup correctness or asymptotic stability.  
*Proof Sketch:* Repatriation is a one-way promotion from $T_2$ into a verified empty $T_1$ slot within $W_k$. Keys never enter an unbounded probe chain in $T_1$, and unpromoted keys remain safely addressable in $T_2$.

**Claim 3 (Space-Pinned Primary Footprint).** At extreme nominal load ($\alpha = 0.95\text{–}0.98$), $T_1$ remains strictly pinned at $N$ primary slots while delegating only overflow ($\sim 13\%\text{–}20\%$) to $T_2$, avoiding the mandatory $2\times$ power-of-two primary array doubling triggered by fixed load-cap tables (`hashbrown` $7/8$ cap; `RobinHoodMap` $0.90$ cap).

---

## 6. Experimental Methodology and Results

### 6.1 Benchmark Environment & Fairness Controls
All benchmarks execute inside a browser Web Worker harness ([`hybrid_hash_v0.23.html`](https://github.com/kirbyjp/Krapivin-Yao-Hybrid-Hash/tree/main/src)) driving a single compiled **Rust/WASM (`+simd128`)** binary built from [`src/lib.rs`](https://github.com/kirbyjp/Krapivin-Yao-Hybrid-Hash/tree/main/src):
* **Zero FFI Boundary Tax:** Each `50{,}000`-operation timed batch executes in a single Rust/WASM call (`bench_run_batch`), isolating pure algorithmic and memory-hierarchy speed (`2 ns` effective timer resolution under browser $100\,\mu\text{s}$ clock quantization).
* **Unified `foldhash 0.2` Hashing:** All standalone controls (`PURE_ELASTIC`, `PURE_FUNNEL`, `PURE_SWISSTABLE`, `PURE_ROBIN_HOOD`) and $T_2$ engines share `foldhash` (`0.2`).
* **Adversarial Clustering & Steady Churn:** Tier-1 `lot` uses a fast multiplicative hash with $10\%$ adversarial hot-bucket clustering (`k % 10 == 0 -> k % 100`) to force realistic overflow pressure, combined with steady churn (`CHURN` delete+insert replacements per batch) and once-per-batch Economic Repatriation (`VACUUM = true`) executed strictly outside the timed lookup window.
* **Single-Core vs. Multi-Core Modes:** `EXPERT: 1` pins execution to a single isolated worker (preventing shared L3/DRAM bandwidth noise, consistent with `opthash-rs` benchmarking rules), while `PERF: 8` measures behavior under full 8-worker shared-L3 contention.
* **Integrity Verification:** Every run verifies an identical deterministic 64-bit cumulative lookup checksum across all compared variants.

### 6.2 `v0.22` 5-Variant Power-of-Two Baseline (`1/8 EXPERT`, $\alpha = 0.95$)
Initial single-core power-of-two runs at $2^{17}$ (`131,072` slots, `CHURN = 200`, `checksum = 17001465150769638795`) and $2^{20}$ (`1,048,576` slots, `CHURN = 2,000`, `checksum = 11218363040974587536`) established the baseline speedup over standalone `opthash-rs` (using `std::collections::HashMap` as `PURE_RTOA`'s $T_2$):

* **$2^{17}$ Capacity (`124,518` entries):** `PURE_ELASTIC` ($0.162\,\mu\text{s}$ Med / $0.284\,\mu\text{s}$ P99), `PURE_FUNNEL` ($0.134\,\mu\text{s}$ / $0.242\,\mu\text{s}$), `PURE_RTOA` ($0.044\,\mu\text{s}$ / $0.114\,\mu\text{s}$), `HYBRID_ELASTIC` ($0.062\,\mu\text{s}$ / $0.160\,\mu\text{s}$, **$+61.7\%$ Med**), `HYBRID_FUNNEL` ($0.052\,\mu\text{s}$ / $0.140\,\mu\text{s}$, **$+61.2\%$ Med**), with `Avg Window = 2.37`, `X-ing/1k = 18.22`, and `Avg T2 Size = 22,436–22,444`.
* **$2^{20}$ Capacity (`996,147` entries):** `PURE_ELASTIC` ($0.208\,\mu\text{s}$ / $0.342\,\mu\text{s}$), `PURE_FUNNEL` ($0.202\,\mu\text{s}$ / $0.332\,\mu\text{s}$), `PURE_RTOA` ($0.076\,\mu\text{s}$ / $0.126\,\mu\text{s}$), `HYBRID_ELASTIC` ($0.074\,\mu\text{s}$ / $0.128\,\mu\text{s}$, **$+64.4\%$ Med / $+62.6\%$ P99**), `HYBRID_FUNNEL` ($0.084\,\mu\text{s}$ / $0.138\,\mu\text{s}$, **$+58.4\%$ Med / $+58.4\%$ P99**), with `Avg Window = 2.18`, `X-ing/1k = 4.93`, and `Avg T2 Size = 131,383`.

### 6.3 `v0.23` 7-Variant Results (Swiss Table & Robin Hood Controls, Post-Tax Reduction)
To evaluate RTOA against modern industry-standard SIMD open addressing and classical reordering under identical `foldhash` hashing, `v0.23` added **`PURE_SWISSTABLE`** (`hashbrown::HashMap`) and **`PURE_ROBIN_HOOD`** (contiguous Robin Hood hashing with backward-shift deletion) and switched `PURE_RTOA`'s $T_2$ to `hashbrown`.

### 6.4 Empirical Variant Suitability & Operating Envelope Matrix

| Engine Variant | Works Nominal? | Does it Exceed? (Peak Workload Strengths) | Microarchitectural Trade-offs / Failure Modes |
| :--- | :--- | :--- | :--- |
| **`PURE_ELASTIC`** *(opthash Control)* | **Yes** — Constant-time O(1) bounds without reordering. | **No** — Higher physical latency floor across all gauntlets. | Accumulates memory entropy over time; lacks L1 cache-line compaction. |
| **`PURE_FUNNEL`** *(opthash Control)* | **Yes** — Baseline control for funnel probe sequences. | **No** — Outperformed by SIMD SwissTable and Robin Hood. | Lacks SIMD bitmask filtering and dynamic cache-line promotion. |
| **`PURE_SWISSTABLE`** *(hashbrown + foldhash)* | **Yes** — Industry standard 16-slot SIMD control-byte architecture. | **Yes (in Uniform Negative DDoS)** — Rejects non-existent keys in a single pass (76 ns) without 2-tier overhead. | Severe P99 tail degradation under 99.9% load saturation (up to 664 ns P99) as SIMD buckets spill across RAM cache boundaries. |
| **`PURE_ROBIN_HOOD`** *(foldhash Reordering)* | **Yes** — Minimizes probe-count variance via element displacement. | **Yes (in Uniform Low-Churn Workloads)** — Fast median lookups (54–74 ns) under balanced traffic. | Vulnerable to P99 tail latency spikes under heavy churn and access skews (up to 1,572 ns P99) due to displacement cascades. |
| **`PURE_RTOA`** *(L1 64B + hashbrown T2)* | **Yes** — O(1) search guarantees backed by T2 overflow stability. | **Yes (DOMINATES in Zipf Skew & 99.9% Saturation)** — Reached **46 ns median latency (#1 overall)** and **376 ns P99 tail** at 99.9% load by keeping T2 occupancy under 10%. | Requires AIMD window collapse (W → 0) during uniform negative DDoS floods to eliminate 2-tier search penalty. |
| **`HYBRID_ELASTIC`** *(L1 64B + Elastic T2)* | **Yes** — Pairs L1 cache shield with Elastic Hashing stability tier. | **Moderately** — 12–59% speedups over standalone `PURE_ELASTIC`. | Bound by Elastic T2's baseline latency floor on raw nanosecond speed. |
| **`HYBRID_FUNNEL`** *(L1 64B + Funnel T2)* | **Yes** — Combines T1 cache-line promotion with Funnel T2 overflow. | **Yes (DOMINATES in Tail Latency Control)** — Achieved **#1 lowest P99 tail spike (114 ns)** under 99.9% memory saturation. | Median latency (54 ns) slightly behind `PURE_RTOA` (46 ns). |

### Run A: Multi-Core L3 Contention (`8/8 PERF`, $2^{17} = 131{,}072$ slots, $\alpha = 0.95$, `CHURN = 200`, `checksum = 181245`)

| Variant Label | Median (µs) | P99 (µs) | StdDev | Avg Window | X-ing/1k* | Avg $T_2$ Size | Healed |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`PURE_ELASTIC`** (`opthash`) | $0.280$ | $1.144$ | $0.1843$ | $0.00$ | $0.00$ | $124{,}518$ | $0$ |
| **`PURE_FUNNEL`** (`opthash`) | $0.284$ | $1.148$ | $0.1981$ | $0.00$ | $0.00$ | $124{,}518$ | $0$ |
| **`PURE_SWISSTABLE`** (`hashbrown`) | $0.128$ | $0.716$ | $0.1191$ | $0.00$ | $0.00$ | $124{,}518$ | $0$ |
| **`PURE_ROBIN_HOOD`** (`foldhash`) | $0.098$ | $0.706$ | $0.1034$ | $0.00$ | $0.00$ | $124{,}518$ | $0$ |
| **`PURE_RTOA`** ($T_1$ + `hashbrown`) | **$0.058$** | **$0.502$** | **$0.0870$** | $2.17$ | $4.11$ | $15{,}488$ | $25{,}942$ |
| **`HYBRID_ELASTIC`** ($T_1$ + `Elastic`) | **$0.064$** | $0.564$ | $0.1063$ | $2.17$ | $4.11$ | $15{,}488$ | $25{,}941$ |
| **`HYBRID_FUNNEL`** ($T_1$ + `Funnel`) | **$0.064$** | $0.578$ | $0.0945$ | $2.17$ | $4.11$ | $15{,}488$ | $25{,}945$ |

### Run B: Isolated Single-Core DRAM & Churn Stress (`1/8 EXPERT`, $2^{21} = 2{,}097{,}152$ slots, $\alpha = 0.97$, `CHURN = 25,000`, `checksum = 639058`)

| Variant Label | Median (µs) | P99 (µs) | StdDev | Avg Window | X-ing/1k* | Avg $T_2$ Size | Healed |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`PURE_ELASTIC`** (`opthash`) | $0.264$ | $0.470$ | $0.0656$ | $0.00$ | $0.00$ | $2{,}034{,}237$ | $0$ |
| **`PURE_FUNNEL`** (`opthash`) | $0.240$ | $0.428$ | $0.0610$ | $0.00$ | $0.00$ | $2{,}034{,}237$ | $0$ |
| **`PURE_SWISSTABLE`** (`hashbrown`) | $0.076$ | $0.194$ | $0.0328$ | $0.00$ | $0.00$ | $2{,}034{,}237$ | $0$ |
| **`PURE_ROBIN_HOOD`** (`foldhash`) | $0.054$ | $0.114$ | $0.0282$ | $0.00$ | $0.00$ | $2{,}034{,}237$ | $0$ |
| **`PURE_RTOA`** ($T_1$ + `hashbrown`) | **$0.076$** | **$0.174$** | $0.0460$ | $2.39$ | $17.58$ | $415{,}500$ | $22{,}170$ |
| **`HYBRID_ELASTIC`** ($T_1$ + `Elastic`) | **$0.094$** | $0.268$ | $0.0504$ | $2.39$ | $17.58$ | $415{,}500$ | $22{,}170$ |
| **`HYBRID_FUNNEL`** ($T_1$ + `Funnel`) | **$0.096$** | $0.198$ | $0.0366$ | $2.39$ | $17.58$ | $415{,}500$ | $22{,}170$ |

*\*Note on `Avg Window = 0.00` and `X-ing/1k = 0.00` for `PURE_*` rows: `X-ing/1k` instruments boundary crossings inside Tier-1 `lot` (`idx >> 4`). Standalone `PURE_*` controls bypass `lot` completely and do not expose internal cache-line crossing counts from external crates; `0.00` indicates Tier-1 is bypassed rather than zero physical cache crossings.*

### 6.5 Why the Observed Speedups, Ties, and Trade-offs Occur
1. **Why RTOA Accelerates `opthash-rs` by $60\%\text{–}77\%$:** Standalone `Elastic` and `Funnel` guarantee strong static probe bounds at high load, but each lookup computes a full `foldhash` mix and traverses level/bucket structures across cache lines ($240\text{–}284\,\text{ns}$). Placing RTOA's $T_1$ shield in front resolves $\sim 80\%\text{–}87\%$ of queries inside a single 64-byte cache line (`Avg Window` $2.17\text{–}2.39$), cutting median latency to **$64\text{–}96\,\text{ns}$** and P99 by **$43\%\text{–}54\%$**.
2. **Why `PURE_RTOA` Matches `PURE_SWISSTABLE` on 1 Core and Beats It Under Multi-Core L3 Contention:** On an isolated core inside DRAM ($2^{21}$), `hashbrown` maintains speed by enforcing a $7/8$ load cap—doubling its backing allocation to $4{,}194{,}304$ slots ($48.5\%$ effective density) so most queries hit in one 16-byte SIMD control group. Even with $T_1$ pinned at $2{,}097{,}152$ slots ($97\%$ nominal load) and $20.4\%$ overflow (`415,500` keys) under `CHURN = 25,000`, `PURE_RTOA` ties `PURE_SWISSTABLE` on median ($0.076\,\mu\text{s}$) and beats it by **$+10.31\%$ on P99** ($0.174\,\mu\text{s}$ vs. $0.194\,\mu\text{s}$). When 8 workers compete for shared L3 bandwidth (`8/8 PERF`), `PURE_RTOA` (`0.058 µs`), `HYBRID_ELASTIC`, and `HYBRID_FUNNEL` (`0.064 µs`) pull ahead of `PURE_SWISSTABLE` (`0.128 µs`) by **$50.0\%\text{–}54.7\%$**.
3. **Why `PURE_ROBIN_HOOD` Leads Single-Core Raw Speed at $2^{21}$ (Space vs. Speed Trade-off):** `RobinHoodMap` sizes to $\lceil N / 0.90 \rceil$ rounded up to $4{,}194{,}304$ contiguous slots ($48.5\%$ effective density, $\sim 100\,\text{MB}$ per worker). At $<50\%$ density in a single flat array with zero secondary-tier indirection and backward-shift deletes, most lookups resolve at probe distance $0\text{–}1$ ($0.054\,\mu\text{s}$). This comes at the cost of $2\times$ primary array memory—the exact constraint RTOA's pinned $T_1$ avoids.
4. **Why Extreme Churn (`CHURN = 25,000`) Increases $T_2$ Spillover:** When `AIMD` holds `w` near $2.39$, $25{,}000$ new churn insertions per batch attempt placement in only $2\text{–}3$ slots of a $97\%$-full `lot`, raising $T_2$ occupancy to $415{,}500$ keys ($20.4\%$) before `hot >= 4` repatriation triggers. Lookups on those spilled keys pay a $T_1$ probe before entering $T_2$, explaining why `HYBRID_ELASTIC` ($0.094\,\mu\text{s}$) trails `PURE_RTOA` ($0.076\,\mu\text{s}$) slightly under peak churn while still beating standalone `opthash` by $>60\%$.

##### 6.5 Empirical Harness Evaluation and Microarchitectural Trade-Offs

When deploying Repatriation Tiered Open Addressing (RTOA) as a dynamic $T_1$ locality harness in front of established single-tier engines ($T_2$ backings such as Google SwissTable or Robin Hood) [1], the system exhibits distinct performance envelopes governed by workload access patterns:

| Operational Regime | Baseline Engine Behavior | Harness Behavior ($T_1 + T_2$) | Microarchitectural Bottleneck / Failure Mode | Harness Mitigation (Section 4.5) |
| :--- | :--- | :--- | :--- | :--- |
| **Pareto / Zipf Skew**<br>(80/20 & 85/5 Traffic) | Probe chains scan RAM; SwissTable SIMD buckets spill under load. | **Dominates (46–50 ns Med)**<br>$T_1$ L1 shield absorbs ~85–95% of active lookups. | None; Economic Repatriation keeps $T_2$ load factor under 10–35%. | Maintain active $T_1$ window ($W_{\text{max}} = 16$). |
| **Extreme Saturation**<br>($\alpha = 0.999$ Load) | Primary clustering causes P99 tail explosions (1,270 ns in SwissTable). | **Suppresses P99 Tail (598–602 ns)**<br>Hybrid Funnel halves worst-case tail spikes. | High churn increases $T_2$ migration rate; requires frequency filtering. | Enforce `PROMOTE_HOT >= 4` threshold. |
| **Uniform Negative Flood**<br>(30%–75% Missing Keys) | Single-pass SIMD fast-fail (76–184 ns in SwissTable / Robin Hood). | **Regresses (346–374 ns Med)**<br>Non-existent keys scan $T_1$ before $T_2$ fallback. | **Double-Lookup Tax**: 441 crossings per 1k probes incur $T_1$ scan + $T_2$ lookup penalty. | **AIMD Window Collapse** ($W \to 0$) to bypass $T_1$ linear scanning. |

---

#### 6.6 Microarchitectural Analysis of Harness Failure Modes

While RTOA achieves record median speeds under skewed traffic [2], empirical telemetry from high-miss and four-nines saturation gauntlets ($\alpha = 0.9999$) reveals two critical harness friction points:

1. **The Double-Lookup $T_1$ Probing Tax**:
   Under sustained non-existent key floods (e.g., `SYN_FLOOD` with `MISS_RATIO = 0.75`), an un-adapted $T_1$ search window remains expanded at $W_{\text{max}} = 16$. Because non-existent keys are absent from $T_1$, probes execute up to 16 linear comparisons before crossing into $T_2$. This results in a high crossing rate (`crossingsPer1k: 441.37`), causing $T_1$ to act as an un-filtered latency obstacle rather than an L1 shield.

2. **Standalone Robin Hood Resilience at Four-Nines Saturation**:
   Under uniform 99.99% load capacity ($\alpha = 0.9999$), standalone Robin Hood achieved a median latency of **198 ns** by leveraging Probe Sequence Length (PSL) displacement sorting to equalize search chain variance. In contrast, an un-adapted RTOA harness registered **374 ns** under the same uniform conditions due to the $T_1$ fallback penalty.

#### 6.7 Architectural Resolution via AIMD Window Collapse

To eliminate the double-lookup tax when harnessing SwissTable or Robin Hood, the RTOA engine incorporates an active feedback loop:

$$\text{If } \text{crossingsPer1k} > 200 \implies W_{k+1} = \lfloor \beta \cdot W_k \rfloor \quad (\beta < 1, \, W \to 0)$$

When missing-key floods occur, the controller triggers a **Multiplicative Decrease**, dropping $W \to 0$. This morphs RTOA into a pure pass-through harness, delegating 100% of probes directly to $T_2$'s native SIMD bitmasks or PSL reordering routines. Once Zipf traffic skews resume, **Additive Increase** expands $W$ back out, re-establishing the 46 ns L1 cache shield.

*(Raw JSON proof artifacts and the Rust/WASM bridge source are archived in [`results/`](https://github.com/kirbyjp/Krapivin-Yao-Hybrid-Hash/tree/main/results) and [`src/`](https://github.com/kirbyjp/Krapivin-Yao-Hybrid-Hash/tree/main/src).)*

---

## 7. Related Work & System Lineage
* **Theoretical Foundations:**
  * Yao, A. C. (1985). *Uniform hashing is optimal*. (Worst-case static probing lower bounds.)
  * Farach-Colton, M., Krapivin, A., & Kuszmaul, W. (2025). *Optimal Bounds for Open Addressing Without Reordering* ([`arXiv:2501.02305`](https://arxiv.org/abs/2501.02305)). (Proved optimal $O(1)$ bounds under strict no-reordering constraints.)
* **Precursor Architecture & Physical Mechanics:**
  * Kirby, J. [`SVET`](https://github.com/kirbyjp/SVET). (Introduced the physical mechanics of Vacuum defragmentation, Pressure-driven AIMD window scaling, and bounded physical memory envelopes.)
  * Kirby, J. [`SVET-Prime-Proofline`](https://github.com/kirbyjp/SVET-Prime-Proofline). (Established the early policy harness, multi-threaded Web Worker swarm telemetry, and browser-based benchmark architecture.)
* **Reference Software & Subsystem Engines:**
  * Ang, A. [`opthash-rs`](https://github.com/aaron-ang/opthash-rs). (SIMD-accelerated Elastic and Funnel open-addressed hash tables in Rust, utilized as standalone controls and $T_2$ backing engines.)
  * `hashbrown` (Rust Swiss Tables port of Google `absl::flat_hash_map`) & `foldhash`. (Industry-standard 16-byte SIMD control-group open addressing.)
* **Reordering & Cache-Conscious Systems:**
  * Pagh, R. & Rodler, F. F. (2001) *Cuckoo Hashing*; Celis, P. (1986) *Robin Hood Hashing*. (Classical reordering schemes; Robin Hood serves as our $\alpha = 0.95\text{–}0.97$ contiguous control.)
  * David, T. et al. *CLHT (Cache-Line Hash Table)* & Meta *Folly F14*. (Demonstrate hardware cache-line alignment benefits, reinforcing RTOA's 64-byte $\beta$-window primary tier.)

---

## 8. Limitations
1. **Cache-Line Alignment Dependency:** Peak Tier-1 efficiency assumes $\omega_{\max}$ is tuned to the host CPU's physical cache-line width ($\beta = 64$ bytes $= 16$ `u32` slots).
2. **Repatriation Idle-Time:** In strictly write-only or static read-only workloads with zero deletions, the Vacuum trigger remains inactive; RTOA behaves as a static two-tier table backed by $T_2$'s $O(1)$ guarantees.
3. **High-Turnover Spillover Under Tight `AIMD` Windows:** When `AIMD` keeps `w` near $2$ during massive batch churn ($\ge 20{,}000$ replacements/batch), newly inserted keys spill into $T_2$ at higher rates until read misses satisfy $\text{hot} \ge 4$.
4. **Memory-Constrained vs. Half-Loaded Reordering:** When double primary memory ($2\times$ slot capacity) is acceptable, half-loaded flat Robin Hood tables can outperform two-tier lookup latency on a single core; RTOA's advantage holds when primary slot capacity must stay dense or under shared multi-core L3 contention.

---

## 9. Workload Applicability and Fragmentation Resistance

Modern data-center systems rarely operate under the static, read-heavy assumptions used in classical open-addressing theory. Instead, they exhibit **high-churn streaming behavior**, where items are continuously inserted, expired, and deleted. This pattern is dominant in:

* Mail transport queues (e.g., Exchange-style message pipelines)
* Packet filtering and firewall state tables
* Distributed telemetry and event logging systems
* CDN request caches and edge-cache admission structures
* Real-time analytics and ingestion buffers
* Bloom-filter-backed admission and eviction structures

These workloads are not "write-only" but **write-and-expire**, producing a constant stream of insertions and deletions that create **holes** in the primary tier and drive long-term **locality erosion**.

### 9.1 Locality Erosion in Static Models
In classical non-reordering open addressing (including standalone Elastic Hashing), deletions create "stale voids" that cannot be exploited to improve the placement of existing keys. Over time, this produces a **Swiss-cheese fragmentation pattern**:
* Tier-1 (the fast, cache-aligned region) becomes underutilized
* Valid keys remain stranded in Tier-2 or cold buckets
* Entropy accumulates
* Physical locality degrades
* Latency rises despite constant-time probe complexity

Static models have **no mechanism** to reverse this entropy.

### 9.2 RTOA as a Self-Defragmenting Hash Table
RTOA treats deletions in Tier-1 as a **Vacuum Trigger**:
1. A vacated Tier-1 slot becomes an immediate opportunity for compaction.
2. Hot keys in Tier-2 ($\text{hot} \ge 4$) whose locality windows overlap the vacancy are **repatriated** upward.
3. This restores L1 cache-line locality and drains Tier-2 pressure.
4. Over time, the system converges toward a **low-entropy steady state**.

This behavior is analogous to **real-time defragmentation** in memory allocators or **page promotion** in CPU cache hierarchies, giving RTOA continuous **Fragmentation Resistance** even under adversarial churn.

### 9.3 Why High-Churn Workloads Need RTOA
In real systems, the silent performance killer is **fragmentation**, not asymptotic probe count. Write-heavy workloads naturally induce scattered deletions, non-contiguous free space, and long-term drift of hot keys into cold memory regions. RTOA keeps Tier-1 saturated with frequently accessed keys, drains Tier-2 whenever deletions create space, and prevents the "entropy ratchet" that degrades long-running tables.

### 9.4 Systems-Level Interpretation
RTOA aligns with the architectural realities of modern systems: cache-line locality dominates latency, high churn is the norm, tiered memory mirrors RTOA's two-tier structure, and repatriation behaves like incremental compaction and promotion. Empirical Rust/WASM (`+simd128`) telemetry confirms this directly: across $2^{17}\text{–}2^{21}$ capacities at $95\%\text{–}97\%$ saturation, the Adaptive-AIMD controller stabilizes near $\bar{\omega} \approx 2.17\text{–}2.39$ slots—keeping cache-line crossings as low as $4.11$ per $1{,}000$ probes while repatriating tens of thousands of hot keys and compressing median lookup times to $58\text{–}76\,\text{ns}$.

---

## 10. Future Work
1. **Decoupled Insertion vs. Lookup Window:** Using a wider insertion probe envelope (e.g., $4\text{–}8$ slots within the same 64-byte L1 line) while keeping lookup `AIMD` tight near $\bar{\omega} \approx 2.3$ to curb $T_2$ spillover under extreme churn ($\ge 20{,}000$/batch).
2. **Native Linux Core-Pinned Benchmarking:** Porting the 7-variant suite to native `x86_64` / `aarch64` Criterion with hardware performance counters (`L1-dcache-load-misses`, `LLC-load-misses`) and hugepages (`hugetlb`) to validate browser WASM `+simd128` findings on bare-metal AVX2/AVX-512 silicon.
3. **Native Systems & Concurrent Ports:** Exploring explicit memory-layout ports in Zig and concurrent/epoch-reclaimed multi-threaded $T_1/T_2$ designs for kernel, hypervisor, and NUMA-aware page promotion workloads.

---

## 11. Conclusion
RTOA bridges the gap between asymptotic probe-complexity proofs and physical CPU execution. By respecting Krapivin and Yao's static lower bounds as the **Stability Tier ($T_2$)** floor rather than an operational constraint on hot data, RTOA adds a 64-byte **Locality Tier ($T_1$)** and **Economic Repatriation** that deliver $60\%\text{–}77\%$ median latency reductions over standalone `opthash-rs`, match `hashbrown` Swiss Tables on isolated cores ($+10.3\%$ P99 at $2^{21}$), and outperform them by $50\%\text{–}54.7\%$ under shared multi-core L3 contention.
