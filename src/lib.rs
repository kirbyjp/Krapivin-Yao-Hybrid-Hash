use opthash::{ElasticHashMap, FunnelHashMap};

enum Backend {
    Elastic(ElasticHashMap<u32, u64>),
    Funnel(FunnelHashMap<u32, u64>),
}

pub struct Tier2Table {
    backend: Backend,
    scratch: Vec<u32>,
}

impl Tier2Table {
    fn new(algo: u32, capacity: usize) -> Self {
        let backend = match algo {
            1 => Backend::Funnel(FunnelHashMap::with_capacity(capacity)),
            _ => Backend::Elastic(ElasticHashMap::with_capacity(capacity)),
        };
        Self {
            backend,
            scratch: Vec::new(),
        }
    }
}

/// algo: 0 = ElasticHashMap, 1 = FunnelHashMap
#[no_mangle]
pub extern "C" fn tier2_new(algo: u32, capacity: u32) -> *mut Tier2Table {
    Box::into_raw(Box::new(Tier2Table::new(algo, capacity as usize)))
}

#[no_mangle]
pub unsafe extern "C" fn tier2_free(ptr: *mut Tier2Table) {
    if !ptr.is_null() {
        drop(Box::from_raw(ptr));
    }
}

/// Stores (hash in lower 32 bits, hot = 0 in upper 32 bits).
/// Returns 1 if newly inserted, 0 if key already existed.
#[no_mangle]
pub unsafe extern "C" fn tier2_insert(ptr: *mut Tier2Table, key: u32, hash: u32) -> u32 {
    if ptr.is_null() {
        return 0;
    }
    let table = &mut *ptr;
    let packed = hash as u64;
    let prev = match &mut table.backend {
        Backend::Elastic(m) => m.insert(key, packed),
        Backend::Funnel(m) => m.insert(key, packed),
    };
    u32::from(prev.is_none())
}

#[no_mangle]
pub unsafe extern "C" fn tier2_remove(ptr: *mut Tier2Table, key: u32) -> u32 {
    if ptr.is_null() {
        return 0;
    }
    let table = &mut *ptr;
    let removed = match &mut table.backend {
        Backend::Elastic(m) => m.remove(&key),
        Backend::Funnel(m) => m.remove(&key),
    };
    u32::from(removed.is_some())
}

/// Increments `hot` in place on Tier-1 miss if the key is in Tier-2.
#[no_mangle]
pub unsafe extern "C" fn tier2_bump_hot(ptr: *mut Tier2Table, key: u32) -> u32 {
    if ptr.is_null() {
        return 0;
    }
    let table = &mut *ptr;
    let entry = match &mut table.backend {
        Backend::Elastic(m) => m.get_mut(&key),
        Backend::Funnel(m) => m.get_mut(&key),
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
    if ptr.is_null() {
        return 0;
    }
    let table = &*ptr;
    match &table.backend {
        Backend::Elastic(m) => m.len() as u32,
        Backend::Funnel(m) => m.len() as u32,
    }
}

/// Collects [key, hash, ...] pairs with hot >= min_hot into internal scratch buffer.
/// Returns the number of candidate pairs.
#[no_mangle]
pub unsafe extern "C" fn tier2_scan_hot(ptr: *mut Tier2Table, min_hot: u32) -> u32 {
    if ptr.is_null() {
        return 0;
    }
    let table = &mut *ptr;
    table.scratch.clear();
    match &table.backend {
        Backend::Elastic(m) => {
            for (&k, &packed) in m.iter() {
                if ((packed >> 32) as u32) >= min_hot {
                    table.scratch.push(k);
                    table.scratch.push((packed & 0xFFFF_FFFF) as u32);
                }
            }
        }
        Backend::Funnel(m) => {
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
    if ptr.is_null() {
        return core::ptr::null();
    }
    let table = &*ptr;
    table.scratch.as_ptr()
}
