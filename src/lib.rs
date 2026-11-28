use opthash::{ElasticHashMap, FunnelHashMap};
use std::collections::HashMap;

// ============================================================
// PART A: PURE RUST/WASM 5-VARIANT BENCHMARK ENGINE (ZERO FFI TAX)
// ============================================================

enum T2Backend {
    None,
    Std(HashMap<u32, u64>),
    Elastic(ElasticHashMap<u32, u64>),
    Funnel(FunnelHashMap<u32, u64>),
}

impl T2Backend {
    #[inline]
    fn insert(&mut self, key: u32, packed: u64) {
        match self {
            T2Backend::None => {}
            T2Backend::Std(m) => { m.insert(key, packed); }
            T2Backend::Elastic(m) => { m.insert(key, packed); }
            T2Backend::Funnel(m) => { m.insert(key, packed); }
        }
    }

    #[inline]
    fn get(&self, key: u32) -> Option<u64> {
        match self {
            T2Backend::None => None,
            T2Backend::Std(m) => m.get(&key).copied(),
            T2Backend::Elastic(m) => m.get(&key).copied(),
            T2Backend::Funnel(m) => m.get(&key).copied(),
        }
    }

    #[inline]
    fn remove(&mut self, key: u32) {
        match self {
            T2Backend::None => {}
            T2Backend::Std(m) => { m.remove(&key); }
            T2Backend::Elastic(m) => { m.remove(&key); }
            T2Backend::Funnel(m) => { m.remove(&key); }
        }
    }

    #[inline]
    fn bump_hot(&mut self, key: u32) {
        let entry = match self {
            T2Backend::None => None,
            T2Backend::Std(m) => m.get_mut(&key),
            T2Backend::Elastic(m) => m.get_mut(&key),
            T2Backend::Funnel(m) => m.get_mut(&key),
        };
        if let Some(packed) = entry {
            let hot = ((*packed >> 32) as u32).saturating_add(1);
            *packed = ((hot as u64) << 32) | (*packed & 0xFFFF_FFFF);
        }
    }

    #[inline]
    fn len(&self) -> usize {
        match self {
            T2Backend::None => 0,
            T2Backend::Std(m) => m.len(),
            T2Backend::Elastic(m) => m.len(),
            T2Backend::Funnel(m) => m.len(),
        }
    }

    fn collect_hot(&self, min_hot: u32, out: &mut Vec<(u32, usize)>) {
        out.clear();
        match self {
            T2Backend::None => {}
            T2Backend::Std(m) => {
                for (&k, &packed) in m.iter() {
                    if ((packed >> 32) as u32) >= min_hot {
                        out.push((k, (packed & 0xFFFF_FFFF) as usize));
                    }
                }
            }
            T2Backend::Elastic(m) => {
                for (&k, &packed) in m.iter() {
                    if ((packed >> 32) as u32) >= min_hot {
                        out.push((k, (packed & 0xFFFF_FFFF) as usize));
                    }
                }
            }
            T2Backend::Funnel(m) => {
                for (&k, &packed) in m.iter() {
                    if ((packed >> 32) as u32) >= min_hot {
                        out.push((k, (packed & 0xFFFF_FFFF) as usize));
                    }
                }
            }
        }
    }
}

pub struct BenchCtx {
    // Mode: 0=PURE_ELASTIC, 1=PURE_FUNNEL, 2=PURE_RTOA, 3=HYBRID_ELASTIC, 4=HYBRID_FUNNEL
    mode: u32,
    // Policy: 0=AIMD, 1=AVG_DEPTH, 2=VACUUM_PRESSURE, 3=FIXED
    policy_id: u32,
    size: usize,
    fill_count: usize,
    w_min: usize,
    w_max: usize,
    w: usize,
    rng_state: u32,

    lot: Vec<u32>,
    t2: T2Backend,
    keys: Vec<u32>,
    batch_keys: Vec<u32>,
    hot_candidates: Vec<(u32, usize)>,

    batch_idx: usize,
    success_count: u32,
    fail_count: u32,
    total_depth: u64,
    successful_probes: u64,
    window_sum: u64,
    total_ops: u64,
    probes: u64,
    line_crossings: u64,
    healed: u64,
    t2_len_sum: u64,
    t2_len_samples: u64,
    checksum: u64,
    sink: u64,
}

#[inline]
fn next_rand_f64(state: &mut u32) -> f64 {
    *state = state.wrapping_add(0x6D2B_79F5);
    let mut t = *state;
    t = (t ^ (t >> 15)).wrapping_mul(t | 1);
    t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
    ((t ^ (t >> 14)) as f64) / 4294967296.0
}

#[inline]
fn get_hash(k: u32, size: usize) -> usize {
    if k % 10 == 0 {
        (k % 100) as usize % size
    } else {
        ((k as u64).wrapping_mul(1337) % (size as u64)) as usize
    }
}

#[inline]
fn is_pure_mode(mode: u32) -> bool {
    mode == 0 || mode == 1
}

/// mode: 0=PURE_ELASTIC, 1=PURE_FUNNEL, 2=PURE_RTOA, 3=HYBRID_ELASTIC, 4=HYBRID_FUNNEL
/// policy_id: 0=AIMD, 1=AVG_DEPTH, 2=VACUUM_PRESSURE, 3=FIXED
#[no_mangle]
pub extern "C" fn bench_new(
    mode: u32,
    size: u32,
    load: f64,
    w_min: u32,
    w_max: u32,
    policy_id: u32,
    seed: u32,
    batch_size: u32,
) -> *mut BenchCtx {
    let sz = (size as usize).max(16);
    let fill_count = ((sz as f64) * load).floor() as usize;
    let wmin = (w_min as usize).max(1);
    let wmax = (w_max as usize).max(wmin);
    let initial_w = if policy_id == 3 { wmax } else { wmin };

    let t2_init_cap = match mode {
        0 | 1 => fill_count.max(64),
        _ => (fill_count / 4).max(64),
    };

    let t2 = match mode {
        0 => T2Backend::Elastic(ElasticHashMap::with_capacity(t2_init_cap)),
        1 => T2Backend::Funnel(FunnelHashMap::with_capacity(t2_init_cap)),
        2 => T2Backend::Std(HashMap::with_capacity(t2_init_cap)),
        3 => T2Backend::Elastic(ElasticHashMap::with_capacity(t2_init_cap)),
        4 => T2Backend::Funnel(FunnelHashMap::with_capacity(t2_init_cap)),
        _ => T2Backend::Std(HashMap::with_capacity(t2_init_cap)),
    };

    let lot = if is_pure_mode(mode) {
        Vec::new()
    } else {
        vec![0u32; sz]
    };

    let mut ctx = Box::new(BenchCtx {
        mode,
        policy_id,
        size: sz,
        fill_count: fill_count.max(1),
        w_min: wmin,
        w_max: wmax,
        w: initial_w,
        rng_state: seed,
        lot,
        t2,
        keys: Vec::with_capacity(fill_count),
        batch_keys: Vec::with_capacity(batch_size as usize),
        hot_candidates: Vec::new(),
        batch_idx: 0,
        success_count: 0,
        fail_count: 0,
        total_depth: 0,
        successful_probes: 0,
        window_sum: 0,
        total_ops: 0,
        probes: 0,
        line_crossings: 0,
        healed: 0,
        t2_len_sum: 0,
        t2_len_samples: 0,
        checksum: 0,
        sink: 0,
    });

    // Initial Fill
    for i in 1..=(fill_count as u32) {
        ctx.keys.push(i);
        let p = get_hash(i, sz);
        if is_pure_mode(mode) {
            ctx.t2.insert(i, p as u64);
        } else {
            let mut placed = false;
            for s in 0..ctx.w {
                let idx = (p + s) % sz;
                if ctx.lot[idx] == 0 {
                    ctx.lot[idx] = i;
                    placed = true;
                    break;
                }
            }
            if !placed {
                ctx.t2.insert(i, p as u64);
            }
        }
    }

    Box::into_raw(ctx)
}

#[no_mangle]
pub unsafe extern "C" fn bench_free(ptr: *mut BenchCtx) {
    if !ptr.is_null() {
        drop(Box::from_raw(ptr));
    }
}

/// Runs Churn + once-per-batch Vacuum Repatriation + generates batch lookup keys
/// completely OUTSIDE the timed lookup loop.
#[no_mangle]
pub unsafe extern "C" fn bench_prepare_batch(
    ptr: *mut BenchCtx,
    churn: u32,
    vacuum_enabled: u32,
    batch_size: u32,
) {
    if ptr.is_null() {
        return;
    }
    let ctx = &mut *ptr;
    let sz = ctx.size;
    let klen = ctx.keys.len();
    let base_new = 5_000_000u32.wrapping_add((ctx.batch_idx as u32).wrapping_mul(churn.max(1)));

    // 1. Churn
    for c in 0..churn {
        let idx = (next_rand_f64(&mut ctx.rng_state) * (klen as f64)) as usize;
        let old_k = ctx.keys[idx];
        let new_k = base_new.wrapping_add(c);
        let p_new = get_hash(new_k, sz);

        if is_pure_mode(ctx.mode) {
            ctx.t2.remove(old_k);
            ctx.t2.insert(new_k, p_new as u64);
        } else {
            let p_old = get_hash(old_k, sz);
            for s in 0..ctx.w_max {
                let slot = (p_old + s) % sz;
                if ctx.lot[slot] == old_k {
                    ctx.lot[slot] = 0;
                    break;
                }
            }
            ctx.t2.remove(old_k);

            let mut placed = false;
            for s in 0..ctx.w {
                let slot = (p_new + s) % sz;
                if ctx.lot[slot] == 0 {
                    ctx.lot[slot] = new_k;
                    placed = true;
                    break;
                }
            }
            if !placed {
                ctx.t2.insert(new_k, p_new as u64);
            }
        }
        ctx.keys[idx] = new_k;
    }

    // 2. Economic Repatriation (Vacuum) — once per batch, never in Pure modes
    if vacuum_enabled != 0 && !is_pure_mode(ctx.mode) {
        ctx.t2.collect_hot(4, &mut ctx.hot_candidates);
        for &(vk, v_hash) in &ctx.hot_candidates {
            for s in 0..ctx.w {
                let slot = (v_hash + s) % sz;
                if ctx.lot[slot] == 0 {
                    ctx.lot[slot] = vk;
                    ctx.t2.remove(vk);
                    ctx.healed += 1;
                    break;
                }
            }
        }
    }

    // 3. Prepare random lookup keys for the timed batch
    ctx.batch_keys.clear();
    for _ in 0..batch_size {
        let idx = (next_rand_f64(&mut ctx.rng_state) * (klen as f64)) as usize;
        ctx.batch_keys.push(ctx.keys[idx]);
    }
    ctx.batch_idx += 1;
}

/// Executes the entire timed batch inside Rust/WASM in one call.
#[no_mangle]
pub unsafe extern "C" fn bench_run_batch(ptr: *mut BenchCtx) -> u32 {
    if ptr.is_null() {
        return 0;
    }
    let ctx = &mut *ptr;
    let n = ctx.batch_keys.len();
    let mut local_sink = 0u64;

    if is_pure_mode(ctx.mode) {
        for i in 0..n {
            let k = ctx.batch_keys[i];
            ctx.probes += 1;
            if let Some(v) = ctx.t2.get(k) {
                local_sink ^= v;
            }
            ctx.total_ops += 1;
            ctx.checksum = ctx.checksum.wrapping_mul(31).wrapping_add(k as u64);
        }
        ctx.t2_len_sum += ctx.t2.len() as u64;
        ctx.t2_len_samples += 1;
    } else {
        let sz = ctx.size;
        let t2_len_cached = ctx.t2.len();
        let vacuum = (t2_len_cached as f64) / (ctx.fill_count as f64);
        ctx.t2_len_sum += t2_len_cached as u64;
        ctx.t2_len_samples += 1;

        for i in 0..n {
            let k = ctx.batch_keys[i];
            let p = get_hash(k, sz);
            let start_line = p >> 4;
            let mut found = false;
            let mut depth = 0usize;

            for s in 0..ctx.w {
                ctx.probes += 1;
                depth = s + 1;
                let idx = (p + s) % sz;
                if (idx >> 4) != start_line {
                    ctx.line_crossings += 1;
                }
                if ctx.lot[idx] == k {
                    found = true;
                    local_sink ^= k as u64;
                    break;
                }
            }

            let success = found && depth <= 2;
            if found {
                ctx.successful_probes += 1;
                ctx.total_depth += depth as u64;
                ctx.success_count += 1;
                ctx.fail_count = 0;
            } else {
                ctx.fail_count += 1;
                ctx.success_count = 0;
                ctx.t2.bump_hot(k);
            }

            let avg_depth = if ctx.successful_probes > 0 {
                (ctx.total_depth as f64) / (ctx.successful_probes as f64)
            } else {
                1.0
            };

            let next_w: isize = match ctx.policy_id {
                // 0: AIMD
                0 => {
                    if success {
                        ctx.w as isize - 1
                    } else {
                        ctx.w as isize + 1
                    }
                }
                // 1: AVG_DEPTH
                1 => {
                    if (depth as f64) <= avg_depth * 1.5 {
                        ctx.w as isize - 1
                    } else {
                        ctx.w as isize + 2
                    }
                }
                // 2: VACUUM_PRESSURE
                2 => {
                    if vacuum > 0.05 {
                        ctx.w as isize + 2
                    } else if success {
                        ctx.w as isize - 1
                    } else {
                        ctx.w as isize
                    }
                }
                // 3: FIXED
                _ => ctx.w as isize,
            };

            ctx.w = (next_w.max(ctx.w_min as isize).min(ctx.w_max as isize)) as usize;
            ctx.window_sum += ctx.w as u64;
            ctx.total_ops += 1;
            ctx.checksum = ctx.checksum.wrapping_mul(31).wrapping_add(k as u64);
        }
    }

    ctx.sink ^= local_sink;
    n as u32
}

#[no_mangle]
pub unsafe extern "C" fn bench_probes(ptr: *mut BenchCtx) -> u32 {
    if ptr.is_null() { 0 } else { (*ptr).probes as u32 }
}

#[no_mangle]
pub unsafe extern "C" fn bench_line_crossings(ptr: *mut BenchCtx) -> u32 {
    if ptr.is_null() { 0 } else { (*ptr).line_crossings as u32 }
}

#[no_mangle]
pub unsafe extern "C" fn bench_healed(ptr: *mut BenchCtx) -> u32 {
    if ptr.is_null() { 0 } else { (*ptr).healed as u32 }
}

#[no_mangle]
pub unsafe extern "C" fn bench_avg_w(ptr: *mut BenchCtx) -> f64 {
    if ptr.is_null() {
        return 0.0;
    }
    let ctx = &*ptr;
    if is_pure_mode(ctx.mode) || ctx.total_ops == 0 {
        0.0
    } else {
        (ctx.window_sum as f64) / (ctx.total_ops as f64)
    }
}

#[no_mangle]
pub unsafe extern "C" fn bench_avg_t2(ptr: *mut BenchCtx) -> f64 {
    if ptr.is_null() {
        return 0.0;
    }
    let ctx = &*ptr;
    if ctx.t2_len_samples == 0 {
        0.0
    } else {
        (ctx.t2_len_sum as f64) / (ctx.t2_len_samples as f64)
    }
}

#[no_mangle]
pub unsafe extern "C" fn bench_checksum_lo(ptr: *mut BenchCtx) -> u32 {
    if ptr.is_null() { 0 } else { ((*ptr).checksum & 0xFFFF_FFFF) as u32 }
}

#[no_mangle]
pub unsafe extern "C" fn bench_checksum_hi(ptr: *mut BenchCtx) -> u32 {
    if ptr.is_null() { 0 } else { (((*ptr).checksum >> 32) & 0xFFFF_FFFF) as u32 }
}

#[no_mangle]
pub unsafe extern "C" fn bench_sink(ptr: *mut BenchCtx) -> u32 {
    if ptr.is_null() { 0 } else { ((*ptr).sink & 0xFFFF_FFFF) as u32 }
}

// ============================================================
// PART B: JS_FORMULA TIER-2 BRIDGE (FOR CUSTOM JS FORMULAS)
// ============================================================

enum BridgeBackend {
    Elastic(ElasticHashMap<u32, u64>),
    Funnel(FunnelHashMap<u32, u64>),
}

pub struct Tier2Table {
    backend: BridgeBackend,
    scratch: Vec<u32>,
}

#[no_mangle]
pub extern "C" fn tier2_new(algo: u32, capacity: u32) -> *mut Tier2Table {
    let backend = match algo {
        1 => BridgeBackend::Funnel(FunnelHashMap::with_capacity(capacity as usize)),
        _ => BridgeBackend::Elastic(ElasticHashMap::with_capacity(capacity as usize)),
    };
    Box::into_raw(Box::new(Tier2Table {
        backend,
        scratch: Vec::new(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn tier2_free(ptr: *mut Tier2Table) {
    if !ptr.is_null() {
        drop(Box::from_raw(ptr));
    }
}

#[no_mangle]
pub unsafe extern "C" fn tier2_insert(ptr: *mut Tier2Table, key: u32, hash: u32) -> u32 {
    if ptr.is_null() { return 0; }
    let table = &mut *ptr;
    let packed = hash as u64;
    let prev = match &mut table.backend {
        BridgeBackend::Elastic(m) => m.insert(key, packed),
        BridgeBackend::Funnel(m) => m.insert(key, packed),
    };
    u32::from(prev.is_none())
}

#[no_mangle]
pub unsafe extern "C" fn tier2_remove(ptr: *mut Tier2Table, key: u32) -> u32 {
    if ptr.is_null() { return 0; }
    let table = &mut *ptr;
    let removed = match &mut table.backend {
        BridgeBackend::Elastic(m) => m.remove(&key),
        BridgeBackend::Funnel(m) => m.remove(&key),
    };
    u32::from(removed.is_some())
}

#[no_mangle]
pub unsafe extern "C" fn tier2_bump_hot(ptr: *mut Tier2Table, key: u32) -> u32 {
    if ptr.is_null() { return 0; }
    let table = &mut *ptr;
    let entry = match &mut table.backend {
        BridgeBackend::Elastic(m) => m.get_mut(&key),
        BridgeBackend::Funnel(m) => m.get_mut(&key),
    };
    if let Some(packed) = entry {
        let hot = ((*packed >> 32) as u32).saturating_add(1);
        *packed = ((hot as u64) << 32) | (*packed & 0xFFFF_FFFF);
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn tier2_len(ptr: *mut Tier2Table) -> u32 {
    if ptr.is_null() { return 0; }
    let table = &*ptr;
    match &table.backend {
        BridgeBackend::Elastic(m) => m.len() as u32,
        BridgeBackend::Funnel(m) => m.len() as u32,
    }
}

#[no_mangle]
pub unsafe extern "C" fn tier2_scan_hot(ptr: *mut Tier2Table, min_hot: u32) -> u32 {
    if ptr.is_null() { return 0; }
    let table = &mut *ptr;
    table.scratch.clear();
    match &table.backend {
        BridgeBackend::Elastic(m) => {
            for (&k, &packed) in m.iter() {
                if ((packed >> 32) as u32) >= min_hot {
                    table.scratch.push(k);
                    table.scratch.push((packed & 0xFFFF_FFFF) as u32);
                }
            }
        }
        BridgeBackend::Funnel(m) => {
            for (&k, &packed) in m.iter() {
                if ((packed >> 32) as u32) >= min_hot {
                    table.scratch.push(k);
                    table.scratch.push((packed & 0xFFFF_FFFF) as u32);
                }
            }
        }
    }
    (table.scratch.len() / 2) as u32
}

#[no_mangle]
pub unsafe extern "C" fn tier2_scratch_ptr(ptr: *mut Tier2Table) -> *const u32 {
    if ptr.is_null() { return core::ptr::null(); }
    (*ptr).scratch.as_ptr()
}
