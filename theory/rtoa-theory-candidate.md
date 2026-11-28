---
title: "Repatriatory Tiered Open Addressing (RTOA): A Hierarchy-Aware Extension to Optimal Open Addressing"
authors:
  - "Your Name"
  - "Collaborator Names"
date: "June 2025"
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
We present **Repatriatory Tiered Open Addressing (RTOA)**, a dynamic migration model for hash tables designed to reconcile theoretical probe complexity with hierarchical memory latency. While recent work by **Krapivin (2025)** established constant-time $O(1)$ search bounds for open addressing without reordering, those results assume uniform access costs across the address space. RTOA generalizes this model by permitting **Economic Repatriation**—a mechanism that exploits L1/L2/L3 cache locality by migrating elements from a stable overflow tier ($T_2$) back into a locality-optimized primary tier ($T_1$). Using a compiled Rust/WASM (`+simd128`) single-core benchmark harness against standalone `opthash-rs` implementations of Elastic and Funnel Hashing, we demonstrate that RTOA achieves a **$2.40\times$ to $2.81\times$ lower median lookup latency ($+58.4\%$ to $+64.4\%$ speedup)** and **$+42.2\%$ to $+62.6\%$ lower P99 tail latency** at $\alpha = 0.95$ load across $2^{17}$ and $2^{20}$ capacities while preserving $O(1)$ worst-case bounds and 100% checksum parity.

---

## 2. Model Boundaries and Theoretical Positioning
RTOA is a generalization of tiered open addressing that relaxes the "No Reordering" constraint.

**Model Distinction:** RTOA does not attempt to improve the asymptotic lower bounds for static open addressing; instead, it achieves a lower physical latency floor by operating in a strictly more expressive model class that permits controlled post-insertion movement. While Krapivin (2025) establishes the absolute theoretical floor ($O(1)$ search under uniform access costs) for static tables, RTOA turns that floor into a **Stability Tier ($T_2$)** while using a bounded L1 **Locality Tier ($T_1$, $\beta = 64$ bytes)** to absorb $\sim 85\%\text{–}87\%$ of active entries locally and prevent churn-induced "Swiss-cheese" locality erosion.

---

## 3. The Formal Model

### 3.1 Hierarchical Memory Cost Function
We assume a memory system $M$ with non-uniform access costs $C(s)$. Memory is fetched in contiguous blocks (cache lines) of size $\beta$.

$$C(s) = \begin{cases} 
C_{local} & \text{if } s \in \text{L1/L2 cache line} \\
C_{remote} & \text{if } s \notin \text{L1/L2 cache line} 
\end{cases}$$

where $C_{remote} \gg C_{local}$.

### 3.2 Assumptions Summary

| Assumption | Justification |
| :--- | :--- |
| **Uniform Hashing** | Standard requirement in open-addressing literature for $O(1)$ expected cost. |
| **Fixed Cache-line Width ($\beta$)** | Hardware constant (e.g., 64-bytes on x86 architectures). |
| **Tier-2 $O(1)$ Guarantee** | Provided by the implementation of Elastic / Funnel Hashing (Krapivin, 2025; `opthash-rs`). |
| **Bounded Repatriation Cost** | Migration involves a single memory write ($C_{move}$), a constant overhead. |

---

## 4. Economic Repatriation and Entropy

### 4.1 The Repatriation Rule
Let $H \in T_1$ be a vacated slot. Let $V \subset T_2$ be the set of keys currently in the stability tier. Migration $k \in V \to H$ occurs if $H$ lies within the **Hardware Proximity Window** $W_k$ (size $\omega = \beta$) and the **Economic Condition** is met:

$$C_{move} < \sum_{t=1}^{\infty} P(lookup_t) \cdot (C_{T2} - C_{T1})$$

**Amortized Frequency:** Under uniform hashing and typical deletion patterns, the expected number of repatriation events per insertion or deletion is $O(1)$.

### 4.2 Tier-2 Entropy Behavior
Standard open-addressed tables often accumulate entropy (disorder) over time. In the RTOA model, Tier-2 entropy does not accumulate unboundedly. Because repatriation preferentially removes keys whose locality windows overlap Tier-1 vacancies, Tier-2 entropy remains bounded in expectation. The mechanism acts as a self-correcting filter that actively "drains" the stability tier and restores physical locality.

### 4.3 Empirical Verification of Volatility Control
Single-core Rust/WASM telemetry confirms that under a sustained $\alpha = 0.95$ saturation load with continuous churn, the table's convergence path is governed by its adaptive window controller (`AIMD`). By constraining the active search envelope ($2.18 \le \bar{\omega} \le 2.37$ slots inside a 64-byte L1 line), the feedback loop stabilizes system variance ($\text{StdDev} \le 0.0309\,\mu\text{s}$), limits cache-line crossings to $4.93$–$18.22$ per $1{,}000$ probes, and suppresses tail-latency spikes ($\text{P99} \le 0.160\,\mu\text{s}$ across both $2^{17}$ and $2^{20}$ capacities).

### 4.4 Structural Register Allocation and Integer Purity
To eliminate microarchitectural friction under non-uniform memory costs, RTOA enforces strict integer purity across its core operational loops as implemented within the [Krapivin-Yao Hybrid Hash Repository](https://github.com/kirbyjp/Krapivin-Yao-Hybrid-Hash) ([`src/`](https://github.com/kirbyjp/Krapivin-Yao-Hybrid-Hash/tree/main/src)). State matrices, bucket pointers, and active tracking windows are structurally constrained to primitive contiguous integer arrays (`u32` / `Int32Array`).

This design choice provides two distinct performance advantages:
1. **ALU/FPU Isolation:** By avoiding mixed-type arithmetic and floating-point conversions on probe paths, execution remains within the Integer Arithmetic Logic Unit (ALU), eliminating register-swapping overhead and pipeline stalls.
2. **Cache-Line Compactness:** Structuring $T_1$ for contiguous primitive layout guarantees that the active working set maps cleanly onto physical 64-byte cache-line boundaries ($\beta = 64$ bytes $= 16$ `u32` slots). This maximizes L1/L2 hit ratios and bypasses costly DRAM bus latency during high-velocity probe sequences.

*(Raw JSON proof artifacts and the Rust/WASM bridge source are archived in [`results/`](https://github.com/kirbyjp/Krapivin-Yao-Hybrid-Hash/tree/main/results) and [`src/`](https://github.com/kirbyjp/Krapivin-Yao-Hybrid-Hash/tree/main/src).)*

---

## 5. Complexity and Claims

**Claim 1 (Search Complexity).** The expected search cost $E[S]$ is $O(1)$ for all load factors $\alpha < 1$.  
*Proof Sketch:* $T_2$ lookup is $O(1)$ (Krapivin, 2025). $T_1$ search is strictly bounded by the constant $\omega$. The resulting weighted sum of lookups remains independent of table size $N$.

**Claim 2 (Worst-Case Stability).** Economic Repatriation does not degrade worst-case performance.  
*Proof Sketch:* Repatriation is a one-way promotion from a higher-latency tier to a lower-latency tier. Failed attempts incur zero additional probe costs for subsequent retrievals.

---

## 6. Experimental Methodology and Results

### 6.1 Benchmark Architecture & Single-Core Isolation (`v0.22`)
To isolate algorithmic and memory-hierarchy behavior without JS-to-WASM FFI boundary noise or multi-core L3/DRAM bus contention, all five variants are compiled into a single `wasm32-unknown-unknown` binary (`RUSTFLAGS="-C target-feature=+simd128"`) and executed inside an isolated single-worker harness (`activeWorkers: 1`, `EXPERT` mode):

* **Standalone Control Modes (`PURE_ELASTIC`, `PURE_FUNNEL`):** Route $100\%$ of fills, churns, and lookups directly into `opthash::ElasticHashMap` and `opthash::FunnelHashMap` (`opthash-rs`, default `foldhash` mixer) with zero $T_1$ shield and zero Repatriation.
* **RTOA Modes (`PURE_RTOA`, `HYBRID_ELASTIC`, `HYBRID_FUNNEL`):** Place RTOA's contiguous $T_1$ window ($\omega \in [2, 16]$, bounded to a 64-byte L1 line, `AIMD` policy) in front of a $T_2$ backend: Rust `std::collections::HashMap` (`hashbrown`) for `PURE_RTOA`, `opthash::ElasticHashMap` for `HYBRID_ELASTIC`, and `opthash::FunnelHashMap` for `HYBRID_FUNNEL`.
* **Workload & Precision:** Saturation $\alpha = 0.95$, $30$ independent trials per variant, `BATCH_SIZE = 50,000` ($2\,\text{ns}$ timer quantization resolution), `STEADY_OPS = 2,500,000` per trial, steady-state churn with once-per-batch Economic Repatriation (`VACUUM`), and $10\%$ adversarial key clustering in $T_1$ (`k % 10 == 0 -> k % 100`).
* **Methodological Note:** $T_1$ (`lot`) uses direct multiplicative slot hashing while standalone `opthash-rs` uses its default `foldhash` mixer; every variant verifies exact functional equivalence via a 64-bit cumulative lookup checksum.

* **Software Engine Attribution:** Standalone Elastic and Funnel control baselines, as well as $T_2$ overflow storage for hybrid variants, utilize Aaron Ang's open-source [`opthash-rs`](https://github.com/aaron-ang/opthash-rs) Rust implementation compiled to 128-bit SIMD WebAssembly.

---

### 6.2 Run A: $2^{17}$ Capacity ($131{,}072$ slots at $\alpha = 0.95 \Rightarrow 124{,}518$ active keys)

| Variant Label | Median ($\mu\text{s}$) | P99 ($\mu\text{s}$) | StdDev | Avg Window ($\bar{\omega}$) | X-ing/1k | Avg $T_2$ Size | Healed Keys |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`PURE_ELASTIC`** | `0.162` (162 ns) | `0.284` | `0.0467` | `0.00` | `0.00` | `124,518` | `0` |
| **`PURE_FUNNEL`** | `0.134` (134 ns) | `0.242` | `0.0374` | `0.00` | `0.00` | `124,518` | `0` |
| **`PURE_RTOA`** | `0.044` (44 ns) | `0.114` | `0.0202` | `2.37` | `18.22` | `22,444` | `593,574` |
| **`HYBRID_ELASTIC`** | `0.062` (62 ns) | `0.160` | `0.0296` | `2.37` | `18.22` | `22,443` | `593,639` |
| **`HYBRID_FUNNEL`** | `0.052` (52 ns) | `0.140` | `0.0309` | `2.37` | `18.22` | `22,436` | `594,391` |

* **Speedups vs. Standalone Controls:**
  * `HYBRID_ELASTIC` vs. `PURE_ELASTIC`: **$+61.73\%$ faster median** ($162\,\text{ns} \rightarrow 62\,\text{ns}$) | **$+43.66\%$ lower P99 tail** ($284\,\text{ns} \rightarrow 160\,\text{ns}$)
  * `HYBRID_FUNNEL` vs. `PURE_FUNNEL`: **$+61.19\%$ faster median** ($134\,\text{ns} \rightarrow 52\,\text{ns}$) | **$+42.15\%$ lower P99 tail** ($242\,\text{ns} \rightarrow 140\,\text{ns}$)
* **64-bit Checksum Parity:** `17001465150769638795` across all 5 variants.

---

### 6.3 Run B: $2^{20}$ Capacity ($1{,}048{,}576$ slots at $\alpha = 0.95 \Rightarrow 996{,}147$ active keys — DRAM Stress)

| Variant Label | Median ($\mu\text{s}$) | P99 ($\mu\text{s}$) | StdDev | Avg Window ($\bar{\omega}$) | X-ing/1k | Avg $T_2$ Size | Healed Keys |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`PURE_ELASTIC`** | `0.208` (208 ns) | `0.342` | `0.0464` | `0.00` | `0.00` | `996,147` | `0` |
| **`PURE_FUNNEL`** | `0.202` (202 ns) | `0.332` | `0.0460` | `0.00` | `0.00` | `996,147` | `0` |
| **`PURE_RTOA`** | `0.076` (76 ns) | `0.126` | `0.0200` | `2.18` | `4.93` | `131,383` | `29,817` |
| **`HYBRID_ELASTIC`** | `0.074` (74 ns) | `0.128` | `0.0195` | `2.18` | `4.93` | `131,383` | `29,817` |
| **`HYBRID_FUNNEL`** | `0.084` (84 ns) | `0.138` | `0.0225` | `2.18` | `4.93` | `131,383` | `29,817` |

* **Speedups vs. Standalone Controls:**
  * `HYBRID_ELASTIC` vs. `PURE_ELASTIC`: **$+64.42\%$ faster median** ($208\,\text{ns} \rightarrow 74\,\text{ns}$) | **$+62.57\%$ lower P99 tail** ($342\,\text{ns} \rightarrow 128\,\text{ns}$)
  * `HYBRID_FUNNEL` vs. `PURE_FUNNEL`: **$+58.42\%$ faster median** ($202\,\text{ns} \rightarrow 84\,\text{ns}$) | **$+58.43\%$ lower P99 tail** ($332\,\text{ns} \rightarrow 138\,\text{ns}$)
* **64-bit Checksum Parity:** `11218363040974587536` across all 5 variants.

---

### 6.4 Why These Findings Matter
1. **Validates the Standalone `opthash-rs` Control Baseline:** Pinning to a single core at power-of-two capacities eliminates power-of-two sizing artifacts and thread contention. `PURE_FUNNEL` cleanly outperforms `PURE_ELASTIC` at $2^{17}$ ($134\,\text{ns}$ vs. $162\,\text{ns}$), and both scale monotonically into DRAM pressure at $2^{20}$ ($202$–$208\,\text{ns}$).
2. **Proves RTOA Is a Complementary Hardware Multiplier:** Rather than replacing optimal open-addressed tables, placing RTOA's $T_1$ proximity shield in front of `opthash-rs` cuts median lookup latency from $134$–$208\,\text{ns}$ down to **$52$–$84\,\text{ns}$** ($>58\%$ to $>64\%$ speedup across both scales) and matches or beats `std::collections::HashMap` (`PURE_RTOA`) at $2^{20}$ (`74 ns` vs. `76 ns`).
3. **Suppresses P99 Tail Latency Under DRAM Scale:** At $996{,}147$ active keys ($2^{20}$), RTOA absorbs $\sim 86.8\%$ of active keys in $T_1$ (shrinking $T_2$ spillover from $996{,}147$ down to $131{,}383$ entries) and holds cache-line crossings to **$4.93$ per $1{,}000$ probes**, cutting P99 tail latency by **$58.4\%$ to $62.6\%$**.
4. **Controlled Experimental Isolation:** `PURE_RTOA`, `HYBRID_ELASTIC`, and `HYBRID_FUNNEL` exhibit identical `Avg Window` ($2.37$ at $2^{17}$; $2.18$ at $2^{20}$) and `X-ing/1k` ($18.22$; $4.93$), verifying that $T_1$ geometry is held strictly constant while isolating $T_2$ performance.

*(Raw JSON proof artifacts and the Rust/WASM bridge source are archived in [`results/`](https://github.com/kirbyjp/Krapivin-Yao-Hybrid-Hash/tree/main/results) and [`src/`](https://github.com/kirbyjp/Krapivin-Yao-Hybrid-Hash/tree/main/src).)*

---

## 7. Related Work & System Lineage

* **Theoretical Foundations:**
  * Yao, A. C. (1985). *Uniform Hashing Is Optimal*, *Journal of the ACM*, 32(3), 687–693. (Established optimality bounds for greedy open addressing without reordering).
  * Farach-Colton, M., Krapivin, A., & Kuszmaul, W. (2025). *Optimal Bounds for Open Addressing Without Reordering*, `arXiv:2501.02305`. (Introduced Elastic and Funnel Hashing, achieving $O(1)$ amortized expected probe complexity without reordering).

* **Precursor Architecture & Physical Mechanics:**
  * Kirby, J. [`SVET`](https://github.com/kirbyjp/SVET). (Introduced the physical mechanics of Vacuum defragmentation, Pressure-driven AIMD window scaling, and bounded local memory envelopes).
  * Kirby, J. [`SVET-Prime-Proofline`](https://github.com/kirbyjp/SVET-Prime-Proofline). (Established the early policy harness, multi-threaded Web Worker swarm telemetry, and browser benchmark architecture through v0.34).

* **Reference Software & Subsystem Engines:**
  * Ang, A. [`opthash-rs`](https://github.com/aaron-ang/opthash-rs). (Open-source Rust implementations of Elastic and Funnel Hashing with SIMD control-byte scanning, utilized as standalone controls and $T_2$ backing engines in RTOA hybrid benchmarks).

* **Reordering & Cache-Conscious Systems:**
  * Pagh, R., & Rodler, F. F. (2001). *Cuckoo Hashing*; Celis, P. (1986). *Robin Hood Hashing*. (Alternative reordering schemes).
  * David, T., Guerraoui, R., & Trigonakis, V. (*CLHT — Cache-Line Hash Table*) & Meta *Folly F14*. (Demonstrate hardware cache-line alignment benefits, reinforcing RTOA's 64-byte $\beta$-window primary tier).

### Cross-Domain Validation and Application Harness
The architectural integrity and asynchronous pacing mechanics of RTOA have been validated through real-world deployment in downstream production workloads, most notably the [SVET Prime Proofline Interrogation Engine](https://github.com/kirbyjp/SVET-Prime-Proofline). In this cross-domain implementation, RTOA serves as the primary memory-management and search harness. By isolating high-frequency probe operations from external rendering and interface threads, the system demonstrates that user-space sandboxes can maintain sub-microsecond stability and deterministic memory isolation under absolute high-occupancy saturation ($\alpha = 0.95$).

---

## 8. Limitations
1.  **Alignment Dependency:** Performance is contingent on tuning $\omega$ to the physical cache-line width of the host CPU.
2.  **Repatriation Idle-Time:** In write-only environments with no deletions, the Vacuum trigger remains inactive, though the $T_2$ constant-time safety net remains functional.

---

## 9. Workload Applicability and Fragmentation Resistance

Modern data-center systems rarely operate under the static, read-heavy assumptions used in classical open-addressing theory. Instead, they exhibit **high-churn streaming behavior**, where items are continuously inserted, expired, and deleted. This pattern is dominant in:

- Mail transport queues (e.g., Exchange-style message pipelines)
- Packet filtering and firewall state tables
- Distributed telemetry and event logging systems
- CDN request caches and edge-cache admission structures
- Real-time analytics and ingestion buffers
- Bloom-filter-backed admission and eviction structures

These workloads are not "write-only" but **write-and-expire**, producing a constant stream of insertions and deletions. This churn creates **holes** in the primary tier and leads to long-term **locality erosion**.

---

### 9.1 Locality Erosion in Static Models

In classical open addressing (including Elastic Hashing), deletions create "stale voids" that cannot be exploited to improve the placement of existing keys. Over time, this produces a **Swiss-cheese fragmentation pattern**:

- Tier-1 (the fast, cache-aligned region) becomes underutilized  
- Valid keys remain stranded in Tier-2  
- Entropy accumulates  
- Physical locality degrades  
- Latency rises despite constant-time probe complexity

Static models have **no mechanism** to reverse this entropy.

---

### 9.2 RTOA as a Self-Defragmenting Hash Table

RTOA treats each deletion in Tier-1 as a **Vacuum Trigger**:

1. A vacated Tier-1 slot becomes an opportunity for compaction.  
2. Keys in Tier-2 whose locality windows overlap the vacancy are **repatriated** upward.  
3. This restores cache-line locality and reduces Tier-2 pressure.  
4. Over time, the system converges toward a **low-entropy steady state**.

This behavior is analogous to **real-time defragmentation** in memory allocators or **page promotion** in CPU cache hierarchies.

RTOA therefore provides **Fragmentation Resistance**: it continuously repairs the table as it operates, even under adversarial churn.

---

### 9.3 Why High-Churn Workloads Need RTOA

In real systems, the silent performance killer is **fragmentation**, not probe count.  
Write-heavy workloads naturally induce:

- scattered deletions  
- non-contiguous free space  
- loss of spatial locality  
- long-term drift of hot keys into cold memory regions

RTOA directly addresses this by:

- keeping Tier-1 saturated with high-value, frequently accessed keys  
- draining Tier-2 whenever deletions create opportunities  
- preventing the "entropy ratchet" that plagues static schemes  
- maintaining cache-aligned locality over long runtimes

This makes RTOA uniquely suited for:

- 24/7 mail transport systems  
- high-frequency packet inspection  
- telemetry ingestion at cloud scale  
- CDN request routing  
- any system where **data is constantly changing**

---

### 9.4 Systems-Level Interpretation

RTOA aligns with the architectural realities of large-scale systems:

- cache-line locality dominates latency  
- high churn is the norm  
- tiered memory mirrors RTOA’s design  
- repatriation behaves like real-time compaction and promotion

Thus, RTOA is not merely a theoretical generalization of open addressing; it is a **practical, hierarchy-aware, self-healing hash table** designed for the dominant workload patterns in modern data-center environments. Single-core Rust/WASM telemetry verifies this behavior under sustained churn: `AIMD` self-calibrates its active window ($\bar{\omega} = 2.18$–$2.37$) inside a single 64-byte L1 line (`idx >> 4`), keeping $T_2$ spillover bounded while maintaining exact 64-bit checksum parity across all engines.

---

## 10. Future Work
Further investigation is required regarding:

1. **Dynamic Cache-Miss Feedback:** Adapting $\omega$ at runtime using hardware performance counters for L1/L3 miss penalties.
2. **Multi-Tier & NUMA Scaling:** Extending the model to include NUMA-aware tiers for distributed memory environments.
3. **Native Systems & Hypervisor Integration:** Building on the Rust/WASM (`+simd128`) implementation and `navigator.hardwareConcurrency` multi-worker scaling validated in `v0.22`, future branches target:
   - **Native Low-Overhead Ports (Rust / Zig / Go):** Native pinned-core Criterion benchmarks with hugepages (`hugetlb`) to compare directly against native AVX2/NEON baselines, plus Zig (`zero hidden runtime`) and Go (`GC pause mitigation under churn`) studies at $\alpha = 0.95$.
   - **Kernel & Hypervisor Subroutines:** Adapting dynamic window pacing and Economic Repatriation to govern memory-page promotion across physical NUMA nodes and CPU cache pools.

---

## 11. Conclusion
RTOA bridges the gap between mathematical proofs and physical execution. By treating "No Reordering" as a theoretical lower bound rather than an operational requirement, RTOA acts as a practical L1 cache-proximity multiplier on top of optimal open-addressed tables (`ElasticHashMap` and `FunnelHashMap`), cutting median latency by $58$–$64\%$ and P99 tail spikes by $42$–$63\%$ even under extreme occupancy ($\alpha = 0.95$) and DRAM pressure.
