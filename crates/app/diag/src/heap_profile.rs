//! Who holds the heap: a sampled live-allocation profile. Developer builds only
//! (`--features heap_profile`, macOS). `JMOD_HEAP_PROFILE=<file>` rewrites
//! `<file>` every few seconds: one `bytes count frame,frame,...` line per stack.
//! `scripts/heap-profile.py` names the frames. See docs/dev/RUN.md.

use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// One sample stands for this many allocated bytes.
const STEP: usize = 256 * 1024;
const DEPTH: usize = 40;
const RECORDS: usize = 1 << 19;
const TABLE: usize = 1 << 21;
const GONE: usize = usize::MAX;

struct Record {
    size: AtomicUsize,
    frames: [AtomicUsize; DEPTH],
}

static RECORD: [Record; RECORDS] =
    [const { Record { size: AtomicUsize::new(0), frames: [const { AtomicUsize::new(0) }; DEPTH] } }; RECORDS];
static NEXT: AtomicUsize = AtomicUsize::new(0);
/// Open addressing: a sampled pointer, and the record it owns.
static KEYS: [AtomicUsize; TABLE] = [const { AtomicUsize::new(0) }; TABLE];
static VALUES: [AtomicUsize; TABLE] = [const { AtomicUsize::new(0) }; TABLE];

thread_local! {
    static LEFT: Cell<usize> = const { Cell::new(STEP) };
}

unsafe extern "C" {
    fn backtrace(frames: *mut *mut c_void, size: c_int) -> c_int;
    fn _dyld_get_image_vmaddr_slide(index: u32) -> isize;
}

fn home(ptr: usize) -> usize {
    (ptr >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 43
}

pub fn alloc(ptr: *mut u8, size: usize) {
    let due = LEFT
        .try_with(|left| {
            let now = left.get();
            left.set(if now > size { now - size } else { STEP });
            now <= size
        })
        .unwrap_or(false);
    if !due || ptr.is_null() {
        return;
    }
    let index = NEXT.fetch_add(1, Relaxed);
    let Some(record) = RECORD.get(index) else { return };
    let mut frames = [std::ptr::null_mut(); DEPTH];
    let n = unsafe { backtrace(frames.as_mut_ptr(), DEPTH as c_int) } as usize;
    for (slot, frame) in record.frames.iter().zip(&frames[..n]) {
        slot.store(*frame as usize, Relaxed);
    }
    record.size.store(size.max(STEP), Relaxed);
    let mut at = home(ptr as usize);
    for _ in 0..TABLE {
        let key = KEYS[at].load(Relaxed);
        if (key == 0 || key == GONE) && KEYS[at].compare_exchange(key, ptr as usize, Relaxed, Relaxed).is_ok() {
            VALUES[at].store(index, Relaxed);
            return;
        }
        at = (at + 1) % TABLE;
    }
}

pub fn dealloc(ptr: *mut u8) {
    let mut at = home(ptr as usize);
    loop {
        match KEYS[at].load(Relaxed) {
            0 => return,
            key if key == ptr as usize => {
                RECORD[VALUES[at].load(Relaxed)].size.store(0, Relaxed);
                KEYS[at].store(GONE, Relaxed);
                return;
            }
            _ => at = (at + 1) % TABLE,
        }
    }
}

/// Start writing the profile when `JMOD_HEAP_PROFILE` names a file.
pub fn start() {
    let Some(path) = std::env::var_os("JMOD_HEAP_PROFILE") else { return };
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(4));
            let mut stacks: HashMap<Vec<usize>, (usize, usize)> = HashMap::new();
            for record in &RECORD[..NEXT.load(Relaxed).min(RECORDS)] {
                let size = record.size.load(Relaxed);
                if size > 0 {
                    let frames = record.frames.iter().map(|f| f.load(Relaxed)).take_while(|f| *f != 0).collect();
                    let sum = stacks.entry(frames).or_default();
                    sum.0 += size;
                    sum.1 += 1;
                }
            }
            let slide = unsafe { _dyld_get_image_vmaddr_slide(0) };
            let mut text = format!("slide {slide:#x} samples {}\n", NEXT.load(Relaxed));
            for (frames, (bytes, count)) in stacks {
                let frames: Vec<String> = frames.iter().map(|f| format!("{f:#x}")).collect();
                text.push_str(&format!("{bytes} {count} {}\n", frames.join(",")));
            }
            let _ = std::fs::write(&path, text);
        }
    });
}
