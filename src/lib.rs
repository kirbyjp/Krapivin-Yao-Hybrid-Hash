use foldhash::fast::RandomState as FoldRandomState;
use hashbrown::HashMap as HbHashMap;
use opthash::{ElasticHashMap, FunnelHashMap};
use std::hash::{BuildHasher, Hash, Hasher};

// ============================================================
// PART A: CLASSICAL REORDERING CONTROL (ROBIN HOOD + FOLDHASH)
// ============================================================

pub struct RobinHoodMap {
    slots: Vec<Option<(u32, u64, u32)>>, // (key, value, probe_distance)
    mask: usize,
    len: usize,
    hasher: FoldRandomState,
}

impl RobinHoodMap {
    fn with_capacity(cap: usize) -> Self {
        let target = ((cap as f64) / 0.90).ceil() as usize;
        let slots = target.max(64).next_power_of_two();
        Self {
            slots: vec![None; slots],
            mask: slots - 1,
            len: 0,
            hasher: FoldRandomState::default(),
        }
    }

    #[inline]
    fn hash_key(&self, key: u32) -> usize {
        let mut h = self.hasher.build_hasher();
        key.hash(&mut h);
        (h.finish() as usize) & self.mask
    }

    fn insert(&mut self, mut key: u32, mut val: u64) {
        let mut pos = self.hash_key(key);
        let mut dist = 0u32;
        loop {
            match &mut self.slots[pos] {
                None => {
                    self.slots[pos] = Some((key, val, dist));
                    self.len += 1;
                    return;
                }
                Some((existing_k, existing_v, existing_d)) => {
                    if *existing_k == key {
                        *existing_v = val;
                        return;
                    }
                    if *existing_d < dist {
                        std::mem::swap(&mut key, existing_k);
                        std::mem::swap(&mut val, existing_v);
                        std::mem::swap(&mut dist, existing_d);
                    }
                    pos = (pos + 1) & self.mask;
                    dist += 1;
                }
            }
        }
    }

    #[inline]
    fn get(&self, key: u32) -> Option<u64> {
        let mut pos = self.hash_key(key);
        let mut dist = 0u32;
        loop {
            match self.slots[pos] {
                Some((k, v, d)) => {
                    if k == key {
                        return Some(v);
                    }
                    if d < dist {
                        return None;
                    }
                    pos = (pos + 1) & self.mask;
                    dist += 1;
                }
                None => return None,
            }
        }
    }

    fn remove(&mut self, key: u32) -> bool {
        let mut pos = self.hash_key(key);
        let mut dist = 0u32;
        loop {
            match self.slots[pos] {
                Some((k, _, d)) => {
                    if k == key {
                        break;
                    }
                    if d < dist {
                        return false;
                    }
                    pos = (pos + 1) & self.mask;
                    dist += 1;
                }
                None => return false,
            }
        }

        self.len -= 1;
        loop {
            let next = (pos + 1) & self.mask;
            match self.slots[next] {
                Some((nk, nv, nd)) if nd > 0 => {
                    self.slots[pos] = Some((nk, nv, nd - 1));
                    pos = next;
                }
                _ => {
                    self.slots[pos] = None;
                    return true;
                }
            }
        }
    }

    #[inline]
    fn len(&self) -> usize {
        self.len
    }
}

// ============================================================
// PART B: UNIFIED 7-VARIANT BENCHMARK ENGINE (v0.23 + v0.24)
// ============================================================

enum T2Backend {
    None,
    Swiss(HbHashMap<u32, u64>),
    RobinHood(RobinHoodMap),
    Elastic(ElasticHashMap<u32, u64>),
    Funnel(FunnelHashMap<u32, u64>),
}

impl T2Backend {
    #[inline]
    fn insert(&mut self, key: u32, packed: u64) {
        match self {
            T2Backend::None => {}
            T2Backend::Swiss(m) => { m.insert(key, packed); }
            T2Backend::RobinHood(m) => { m.insert(key, packed); }
            T2Backend::Elastic(m) => { m.insert(key, packed); }
            T2Backend::Funnel(m) => { m.insert(key, packed); }
        }
    }

    #[inline]
    fn get(&self, key: u32) -> Option<u64> {
        match self {
            T2Backend::None => None,
            T2Backend::Swiss(m) => m.get(&key).copied(),
            T2Backend::RobinHood(m) => m.get(key),
            T2Backend::Elastic(m) => m.get(&key).copied(),
            T2Backend::Funnel(m) => m.get(&key).copied(),
        }
    }

    #[inline]
    fn remove(&mut self, key: u32) {
        match self {
            T2Backend::None => {}
            T2Backend::Swiss(m) => { m.remove(&key); }
            T2Backend::RobinHood(m) => { m.remove(key); }
            T2Backend::Elastic(m) => { m.remove(&key); }
            T2Backend::Funnel(m) => { m.remove(&key); }
        }
    }

    /// Increments `hot` in T2 and returns Some(hash) at the exact threshold crossing
    /// so VACUUM never has to scan cold mice in T2.
    #[inline]
    fn bump_hot(&mut self, key: u32, promote_hot: u32) -> Option<usize> {
        let entry = match self {
            T2Backend::None | T2Backend::RobinHood(_) => None,
            T2Backend::Swiss(m) => m.get_mut(&key),
            T2Backend::Elastic(m) => m.get_mut(&key),
            T2Backend::Funnel(m) => m.get_mut(&key),
        };
        if let Some(packed) = entry {
            let old_hot = (*packed >> 32) as u32;
            let new_hot = old_hot.saturating_add(1);
            *packed = ((new_hot as u64) << 32) | (*packed & 0xFFFF_FFFF);
            if old_hot < promote_hot && new_hot >= promote_hot {
                return Some((*packed & 0xFFFF_FFFF) as usize);
            }
        }
        None
    }

    #[inline]
    fn len(&self) -> usize {
        match self {
            T2Backend::None => 0,
            T2Backend::Swiss(m) => m.len(),
            T2Backend::RobinHood(m) => m.len(),
            T2Backend::Elastic(m) => m.len(),
            T2Backend::Funnel(m) => m.len(),
        }
    }
}

pub struct BenchCtx {
    mode: u32,
    policy_id: u32,
    size: usize,
    mask: usize,
    is_pow2: bool,
    fill_count: usize,
    w_min: usize,
    w_max: usize,
    w: usize,
    rng_state: u32,

    // v0.24 Workload & Anti-Mice Controls
    hot_key_pct: f64,
    hot_traffic_pct: f64,
    miss_ratio: f64,
    cluster_thresh: u32,
    insert_window: usize, // 0 = use dynamic ctx.w
    t2_admit_only: bool,
    promote_hot: u32,

    lot: Vec<u32>,
    t2: T2Backend,
    keys: Vec<u32>,
    batch_keys: Vec<u32>,
    promote_queue: Vec<(u32, usize)>,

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

#[inline(always)]
fn is_clustered(k: u32, cluster_thresh: u32) -> bool {
    if cluster_thresh == 10 {
        k % 10 == 0
    } else if cluster_thresh == 0 {
        false
    } else {
        (k % 100) < cluster_thresh
    }
}

#[inline(always)]
fn get_hash_pow2(k: u32, mask: usize, cluster_thresh: u32) -> usize {
    if is_clustered(k, cluster_thresh) {
        (k % 100) as usize & mask
    } else {
        ((k as u64).wrapping_mul(1337) as usize) & mask
    }
}

#[inline]
fn get_hash(k: u32, size: usize, mask: usize, is_pow2: bool, cluster_thresh: u32) -> usize {
    if is_pow2 {
        get_hash_pow2(k, mask, cluster_thresh)
    } else if is_clustered(k, cluster_thresh) {
        (k % 100) as usize % size
    } else {
        ((k as u64).wrapping_mul(1337) % (size as u64)) as usize
    }
}

#[inline]
fn is_pure_mode(mode: u32) -> bool {
    matches!(mode, 0 | 1 | 5 | 6)
}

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
    bench_new_v24(
        mode, size, load, w_min, w_max, policy_id, seed, batch_size,
        0.0, 0.0, 0.0, 0.10, 0, 0, 4,
    )
}

#[no_mangle]
pub extern "C" fn bench_new_v24(
    mode: u32,
    size: u32,
    load: f64,
    w_min: u32,
    w_max: u32,
    policy_id: u32,
    seed: u32,
    batch_size: u32,
    hot_key_pct: f64,
    hot_traffic_pct: f64,
    miss_ratio: f64,
    cluster_pct: f64,
    insert_window: u32,
    t2_admit_only: u32,
    promote_hot: u32,
) -> *mut BenchCtx {
    let sz = (size as usize).max(16);
    let is_pow2 = sz.is_power_of_two();
    let mask = if is_pow2 { sz - 1 } else { 0 };
    let fill_count = ((sz as f64) * load).floor() as usize;
    let wmin = (w_min as usize).max(1);
    let wmax = (w_max as usize).max(wmin);
    let initial_w = if policy_id == 3 { wmax } else { wmin };

    let cluster_thresh = (cluster_pct.clamp(0.0, 1.0) * 100.0).round() as u32;
    let ins_w = (insert_window as usize).min(wmax);
    let prom_hot = promote_hot.max(1);

    let t2_init_cap = match mode {
        0 | 1 | 5 | 6 => fill_count.max(64),
        _ => (fill_count / 4).max(64),
    };

    let t2 = match mode {
        0 => T2Backend::Elastic(ElasticHashMap::with_capacity(t2_init_cap)),
        1 => T2Backend::Funnel(FunnelHashMap::with_capacity(t2_init_cap)),
        2 => T2Backend::Swiss(HbHashMap::with_capacity(t2_init_cap)),
        3 => T2Backend::Elastic(ElasticHashMap::with_capacity(t2_init_cap)),
        4 => T2Backend::Funnel(FunnelHashMap::with_capacity(t2_init_cap)),
        5 => T2Backend::Swiss(HbHashMap::with_capacity(t2_init_cap)),
        6 => T2Backend::RobinHood(RobinHoodMap::with_capacity(t2_init_cap)),
        _ => T2Backend::Swiss(HbHashMap::with_capacity(t2_init_cap)),
    };

    let lot = if is_pure_mode(mode) { Vec::new() } else { vec![0u32; sz] };

    let mut ctx = Box::new(BenchCtx {
        mode,
        policy_id,
        size: sz,
        mask,
        is_pow2,
        fill_count: fill_count.max(1),
        w_min: wmin,
        w_max: wmax,
        w: initial_w,
        rng_state: seed,
        hot_key_pct: hot_key_pct.clamp(0.0, 1.0),
        hot_traffic_pct: hot_traffic_pct.clamp(0.0, 1.0),
        miss_ratio: miss_ratio.clamp(0.0, 1.0),
        cluster_thresh,
        insert_window: ins_w,
        t2_admit_only: t2_admit_only != 0,
        promote_hot: prom_hot,
        lot,
        t2,
        keys: Vec::with_capacity(fill_count),
        batch_keys: Vec::with_capacity(batch_size as usize),
        promote_queue: Vec::with_capacity(1024),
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

    let fill_w = if ctx.insert_window > 0 { ctx.insert_window } else { ctx.w };
    for i in 1..=(fill_count as u32) {
        ctx.keys.push(i);
        let p = get_hash(i, sz, mask, is_pow2, cluster_thresh);
        if is_pure_mode(mode) {
            ctx.t2.insert(i, p as u64);
        } else {
            let mut placed = false;
            for s in 0..fill_w {
                let idx = if is_pow2 { (p + s) & mask } else { (p + s) % sz };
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

#[no_mangle]
pub unsafe extern "C" fn bench_prepare_batch(
    ptr: *mut BenchCtx,
    churn: u32,
    vacuum_enabled: u32,
    batch_size: u32,
) {
    if ptr.is_null() { return; }
    let ctx = &mut *ptr;
    let sz = ctx.size;
    let mask = ctx.mask;
    let is_pow2 = ctx.is_pow2;
    let cluster_thresh = ctx.cluster_thresh;
    let klen = ctx.keys.len();
    let base_new = 5_000_000u32.wrapping_add((ctx.batch_idx as u32).wrapping_mul(churn.max(1)));
    let ins_w = if ctx.insert_window > 0 { ctx.insert_window } else { ctx.w };

    for c in 0..churn {
        let idx = (next_rand_f64(&mut ctx.rng_state) * (klen as f64)) as usize;
        let old_k = ctx.keys[idx];
        let new_k = base_new.wrapping_add(c);
        let p_new = get_hash(new_k, sz, mask, is_pow2, cluster_thresh);

        if is_pure_mode(ctx.mode) {
            ctx.t2.remove(old_k);
            ctx.t2.insert(new_k, p_new as u64);
        } else {
            let p_old = get_hash(old_k, sz, mask, is_pow2, cluster_thresh);
            for s in 0..ctx.w_max {
                let slot = if is_pow2 { (p_old + s) & mask } else { (p_old + s) % sz };
                if ctx.lot[slot] == old_k {
                    ctx.lot[slot] = 0;
                    break;
                }
            }
            ctx.t2.remove(old_k);

            if ctx.t2_admit_only {
                // Quarantine 1-hit churn/mice in T2 until they earn promotion
                ctx.t2.insert(new_k, p_new as u64);
            } else {
                let mut placed = false;
                for s in 0..ins_w {
                    let slot = if is_pow2 { (p_new + s) & mask } else { (p_new + s) % sz };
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
        }
        ctx.keys[idx] = new_k;
    }

    // Zero-scan O(promoted) Economic Repatriation
    if vacuum_enabled != 0 && !is_pure_mode(ctx.mode) && !ctx.promote_queue.is_empty() {
        let mut drained = std::mem::take(&mut ctx.promote_queue);
        for (vk, v_hash) in drained.drain(..) {
            if ctx.t2.get(vk).is_none() {
                continue;
            }
            let mut placed = false;
            for s in 0..ins_w {
                let slot = if is_pow2 { (v_hash + s) & mask } else { (v_hash + s) % sz };
                if ctx.lot[slot] == 0 {
                    ctx.lot[slot] = vk;
                    ctx.t2.remove(vk);
                    ctx.healed += 1;
                    placed = true;
                    break;
                }
            }
            if !placed && ctx.promote_queue.len() < 16384 {
                ctx.promote_queue.push((vk, v_hash));
            }
        }
        drained.clear();
    } else if vacuum_enabled == 0 {
        ctx.promote_queue.clear();
    }

    // Prepare lookup batch with optional Zipf/Bimodal Hot Skew & DDoS Miss Ratio
    ctx.batch_keys.clear();
    let use_skew = ctx.hot_key_pct > 0.0 && ctx.hot_traffic_pct > 0.0;
    let hot_len = if use_skew {
        ((klen as f64) * ctx.hot_key_pct).round().max(1.0) as usize
    } else {
        klen
    };
    let hot_len = hot_len.min(klen);
    let cold_span = klen.saturating_sub(hot_len);

    for _ in 0..batch_size {
        let key = if ctx.miss_ratio > 0.0 && next_rand_f64(&mut ctx.rng_state) < ctx.miss_ratio {
            // Guaranteed absent spoofed key (high bit set, disjoint from valid keys)
            0x8000_0000u32 | ((next_rand_f64(&mut ctx.rng_state) * 1_000_000_000.0) as u32)
        } else if use_skew && cold_span > 0 {
            if next_rand_f64(&mut ctx.rng_state) < ctx.hot_traffic_pct {
                let idx = (next_rand_f64(&mut ctx.rng_state) * (hot_len as f64)) as usize;
                ctx.keys[idx]
            } else {
                let idx = hot_len + ((next_rand_f64(&mut ctx.rng_state) * (cold_span as f64)) as usize);
                ctx.keys[idx]
            }
        } else {
            let idx = (next_rand_f64(&mut ctx.rng_state) * (klen as f64)) as usize;
            ctx.keys[idx]
        };
        ctx.batch_keys.push(key);
    }
    ctx.batch_idx += 1;
}

#[no_mangle]
pub unsafe extern "C" fn bench_run_batch(ptr: *mut BenchCtx) -> u32 {
    if ptr.is_null() { return 0; }
    let ctx = &mut *ptr;
    let n = ctx.batch_keys.len();
    let mut local_sink = 0u64;

    if is_pure_mode(ctx.mode) {
        let mut probes = ctx.probes;
        let mut total_ops = ctx.total_ops;
        let mut checksum = ctx.checksum;
        let t2 = &ctx.t2;

        for &k in ctx.batch_keys.iter() {
            probes += 1;
            if let Some(v) = t2.get(k) {
                local_sink ^= v;
            }
            total_ops += 1;
            checksum = checksum.wrapping_mul(31).wrapping_add(k as u64);
        }

        ctx.probes = probes;
        ctx.total_ops = total_ops;
        ctx.checksum = checksum;
        ctx.t2_len_sum += ctx.t2.len() as u64;
        ctx.t2_len_samples += 1;
    } else {
        let t2_len_cached = ctx.t2.len();
        let vacuum = (t2_len_cached as f64) / (ctx.fill_count as f64);
        ctx.t2_len_sum += t2_len_cached as u64;
        ctx.t2_len_samples += 1;

        let sz = ctx.size;
        let mask = ctx.mask;
        let is_pow2 = ctx.is_pow2;
        let cluster_thresh = ctx.cluster_thresh;
        let policy_id = ctx.policy_id;
        let w_min = ctx.w_min;
        let w_max = ctx.w_max;
        let promote_hot = ctx.promote_hot;

        let mut w = ctx.w;
        let mut probes = ctx.probes;
        let mut line_crossings = ctx.line_crossings;
        let mut window_sum = ctx.window_sum;
        let mut total_ops = ctx.total_ops;
        let mut checksum = ctx.checksum;
        let mut success_count = ctx.success_count;
        let mut fail_count = ctx.fail_count;
        let mut successful_probes = ctx.successful_probes;
        let mut total_depth = ctx.total_depth;

        let batch_keys = &ctx.batch_keys;
        let lot = &ctx.lot;
        let t2 = &mut ctx.t2;
        let promote_queue = &mut ctx.promote_queue;

        if is_pow2 {
            for &k in batch_keys.iter() {
                let p = get_hash_pow2(k, mask, cluster_thresh);
                let start_line = p >> 4;
                let mut found = false;
                let mut depth = 0usize;

                for s in 0..w {
                    probes += 1;
                    depth = s + 1;
                    let idx = (p + s) & mask;
                    if (idx >> 4) != start_line {
                        line_crossings += 1;
                    }
                    if lot[idx] == k {
                        found = true;
                        local_sink ^= k as u64;
                        break;
                    }
                }

                let success = found && depth <= 2;
                if found {
                    successful_probes += 1;
                    total_depth += depth as u64;
                    success_count += 1;
                    fail_count = 0;
                } else {
                    fail_count += 1;
                    success_count = 0;
                    if let Some(h) = t2.bump_hot(k, promote_hot) {
                        if promote_queue.len() < 16384 {
                            promote_queue.push((k, h));
                        }
                    }
                }

                w = match policy_id {
                    0 => {
                        if success {
                            if w > w_min { w - 1 } else { w_min }
                        } else if w < w_max {
                            w + 1
                        } else {
                            w_max
                        }
                    }
                    1 => {
                        let avg_depth = if successful_probes > 0 {
                            (total_depth as f64) / (successful_probes as f64)
                        } else {
                            1.0
                        };
                        if (depth as f64) <= avg_depth * 1.5 {
                            if w > w_min { w - 1 } else { w_min }
                        } else {
                            (w + 2).min(w_max)
                        }
                    }
                    2 => {
                        if vacuum > 0.05 {
                            (w + 2).min(w_max)
                        } else if success {
                            if w > w_min { w - 1 } else { w_min }
                        } else {
                            w
                        }
                    }
                    _ => w,
                };

                window_sum += w as u64;
                total_ops += 1;
                checksum = checksum.wrapping_mul(31).wrapping_add(k as u64);
            }
        } else {
            for &k in batch_keys.iter() {
                let p = get_hash(k, sz, mask, false, cluster_thresh);
                let start_line = p >> 4;
                let mut found = false;
                let mut depth = 0usize;

                for s in 0..w {
                    probes += 1;
                    depth = s + 1;
                    let idx = (p + s) % sz;
                    if (idx >> 4) != start_line {
                        line_crossings += 1;
                    }
                    if lot[idx] == k {
                        found = true;
                        local_sink ^= k as u64;
                        break;
                    }
                }

                let success = found && depth <= 2;
                if found {
                    successful_probes += 1;
                    total_depth += depth as u64;
                    success_count += 1;
                    fail_count = 0;
                } else {
                    fail_count += 1;
                    success_count = 0;
                    if let Some(h) = t2.bump_hot(k, promote_hot) {
                        if promote_queue.len() < 16384 {
                            promote_queue.push((k, h));
                        }
                    }
                }

                w = match policy_id {
                    0 => {
                        if success {
                            if w > w_min { w - 1 } else { w_min }
                        } else if w < w_max {
                            w + 1
                        } else {
                            w_max
                        }
                    }
                    1 => {
                        let avg_depth = if successful_probes > 0 {
                            (total_depth as f64) / (successful_probes as f64)
                        } else {
                            1.0
                        };
                        if (depth as f64) <= avg_depth * 1.5 {
                            if w > w_min { w - 1 } else { w_min }
                        } else {
                            (w + 2).min(w_max)
                        }
                    }
                    2 => {
                        if vacuum > 0.05 {
                            (w + 2).min(w_max)
                        } else if success {
                            if w > w_min { w - 1 } else { w_min }
                        } else {
                            w
                        }
                    }
                    _ => w,
                };

                window_sum += w as u64;
                total_ops += 1;
                checksum = checksum.wrapping_mul(31).wrapping_add(k as u64);
            }
        }

        ctx.w = w;
        ctx.probes = probes;
        ctx.line_crossings = line_crossings;
        ctx.window_sum = window_sum;
        ctx.total_ops = total_ops;
        ctx.checksum = checksum;
        ctx.success_count = success_count;
        ctx.fail_count = fail_count;
        ctx.successful_probes = successful_probes;
        ctx.total_depth = total_depth;
    }

    ctx.sink ^= local_sink;
    n as u32
}

#[no_mangle] pub unsafe extern "C" fn bench_probes(ptr: *mut BenchCtx) -> u32 { if ptr.is_null() { 0 } else { (*ptr).probes as u32 } }
#[no_mangle] pub unsafe extern "C" fn bench_line_crossings(ptr: *mut BenchCtx) -> u32 { if ptr.is_null() { 0 } else { (*ptr).line_crossings as u32 } }
#[no_mangle] pub unsafe extern "C" fn bench_healed(ptr: *mut BenchCtx) -> u32 { if ptr.is_null() { 0 } else { (*ptr).healed as u32 } }
#[no_mangle] pub unsafe extern "C" fn bench_avg_w(ptr: *mut BenchCtx) -> f64 {
    if ptr.is_null() { return 0.0; }
    let ctx = &*ptr;
    if is_pure_mode(ctx.mode) || ctx.total_ops == 0 { 0.0 } else { (ctx.window_sum as f64) / (ctx.total_ops as f64) }
}
#[no_mangle] pub unsafe extern "C" fn bench_avg_t2(ptr: *mut BenchCtx) -> f64 {
    if ptr.is_null() { return 0.0; }
    let ctx = &*ptr;
    if ctx.t2_len_samples == 0 { 0.0 } else { (ctx.t2_len_sum as f64) / (ctx.t2_len_samples as f64) }
}
#[no_mangle] pub unsafe extern "C" fn bench_checksum_lo(ptr: *mut BenchCtx) -> u32 { if ptr.is_null() { 0 } else { ((*ptr).checksum & 0xFFFF_FFFF) as u32 } }
#[no_mangle] pub unsafe extern "C" fn bench_checksum_hi(ptr: *mut BenchCtx) -> u32 { if ptr.is_null() { 0 } else { (((*ptr).checksum >> 32) & 0xFFFF_FFFF) as u32 } }
#[no_mangle] pub unsafe extern "C" fn bench_sink(ptr: *mut BenchCtx) -> u32 { if ptr.is_null() { 0 } else { ((*ptr).sink & 0xFFFF_FFFF) as u32 } }

// ============================================================
// PART C: JS_FORMULA TIER-2 BRIDGE (BACKWARDS COMPATIBLE)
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
    Box::into_raw(Box::new(Tier2Table { backend, scratch: Vec::new() }))
}

#[no_mangle] pub unsafe extern "C" fn tier2_free(ptr: *mut Tier2Table) { if !ptr.is_null() { drop(Box::from_raw(ptr)); } }
#[no_mangle] pub unsafe extern "C" fn tier2_insert(ptr: *mut Tier2Table, key: u32, hash: u32) -> u32 {
    if ptr.is_null() { return 0; }
    let table = &mut *ptr;
    let prev = match &mut table.backend {
        BridgeBackend::Elastic(m) => m.insert(key, hash as u64),
        BridgeBackend::Funnel(m) => m.insert(key, hash as u64),
    };
    u32::from(prev.is_none())
}
#[no_mangle] pub unsafe extern "C" fn tier2_remove(ptr: *mut Tier2Table, key: u32) -> u32 {
    if ptr.is_null() { return 0; }
    let table = &mut *ptr;
    let removed = match &mut table.backend {
        BridgeBackend::Elastic(m) => m.remove(&key),
        BridgeBackend::Funnel(m) => m.remove(&key),
    };
    u32::from(removed.is_some())
}
#[no_mangle] pub unsafe extern "C" fn tier2_bump_hot(ptr: *mut Tier2Table, key: u32) -> u32 {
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
    } else { 0 }
}
#[no_mangle] pub unsafe extern "C" fn tier2_len(ptr: *mut Tier2Table) -> u32 {
    if ptr.is_null() { return 0; }
    match &(*ptr).backend {
        BridgeBackend::Elastic(m) => m.len() as u32,
        BridgeBackend::Funnel(m) => m.len() as u32,
    }
}
#[no_mangle] pub unsafe extern "C" fn tier2_scan_hot(ptr: *mut Tier2Table, min_hot: u32) -> u32 {
    if ptr.is_null() { return 0; }
    let table = &mut *ptr;
    table.scratch.clear();
    match &table.backend {
        BridgeBackend::Elastic(m) => for (&k, &p) in m.iter() { if ((p >> 32) as u32) >= min_hot { table.scratch.push(k); table.scratch.push((p & 0xFFFF_FFFF) as u32); } },
        BridgeBackend::Funnel(m) => for (&k, &p) in m.iter() { if ((p >> 32) as u32) >= min_hot { table.scratch.push(k); table.scratch.push((p & 0xFFFF_FFFF) as u32); } },
    }
    (table.scratch.len() / 2) as u32
}
#[no_mangle] pub unsafe extern "C" fn tier2_scratch_ptr(ptr: *mut Tier2Table) -> *const u32 {
    if ptr.is_null() { return core::ptr::null(); }
    (*ptr).scratch.as_ptr()
}
