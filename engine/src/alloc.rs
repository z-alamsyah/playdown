//! Large blocks of memory come straight from the system, and go back to it at
//! once. The allocator of macOS keeps those that nothing uses any more, for the
//! next one: after a few large files they were most of what the engine took, in
//! Activity Monitor too, and so were the gaps between the long texts of chats. The
//! one of glibc keeps some as well.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ptr::null_mut;
use std::sync::OnceLock;

/// Blocks of at least this many bytes. All smaller ones are the allocator's.
const LARGE: usize = 64 * 1024;

pub struct Blocks;

fn is_large(size: usize, align: usize) -> bool {
    size >= LARGE && align <= 4096
}

/// `size` in whole pages. One that is large is far from the end of a `usize`.
fn pages(size: usize) -> usize {
    static PAGE: OnceLock<usize> = OnceLock::new();
    // SAFETY: only reads a constant of the system.
    let page = PAGE.get_or_init(|| unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as usize);
    size.next_multiple_of(*page)
}

/// New pages, full of zeros, at `at` if there is room for them.
fn map(at: *mut u8, size: usize) -> Option<*mut u8> {
    let (rights, kind) = (
        libc::PROT_READ | libc::PROT_WRITE,
        libc::MAP_PRIVATE | libc::MAP_ANON,
    );
    // SAFETY: `at` is only a wish. What is there already is left as it is.
    let block = unsafe { libc::mmap(at.cast(), size, rights, kind, -1, 0) };
    (block != libc::MAP_FAILED).then_some(block.cast())
}

/// SAFETY: these pages are from `map`, and nothing uses them any more.
unsafe fn unmap(at: *mut u8, size: usize) {
    unsafe { libc::munmap(at.cast(), size) };
}

/// The same block with more pages, without a copy of what is in it. `None`:
/// there is no room behind it.
///
/// SAFETY: the block is from `map`, with `old` bytes in whole pages.
#[cfg(target_os = "linux")]
unsafe fn grow(block: *mut u8, old: usize, new: usize) -> Option<*mut u8> {
    let block = unsafe { libc::mremap(block.cast(), old, new, libc::MREMAP_MAYMOVE) };
    (block != libc::MAP_FAILED).then_some(block.cast())
}

/// SAFETY: as above.
#[cfg(not(target_os = "linux"))]
unsafe fn grow(block: *mut u8, old: usize, new: usize) -> Option<*mut u8> {
    let end = block.wrapping_add(old);
    let more = map(end, new - old)?;
    if more == end {
        return Some(block);
    }
    // SAFETY: just mapped, and nobody knows of it.
    unsafe { unmap(more, new - old) };
    None
}

// SAFETY: a block is either from `map` or from `System`, and its layout, which
// is the same for as long as it is there, says which.
unsafe impl GlobalAlloc for Blocks {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if is_large(layout.size(), layout.align()) {
            return map(null_mut(), pages(layout.size())).unwrap_or(null_mut());
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if is_large(layout.size(), layout.align()) {
            return unsafe { self.alloc(layout) };
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        if is_large(layout.size(), layout.align()) {
            return unsafe { unmap(block, pages(layout.size())) };
        }
        unsafe { System.dealloc(block, layout) }
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let (was, is) = (
            is_large(layout.size(), layout.align()),
            is_large(size, layout.align()),
        );
        if !was && !is {
            return unsafe { System.realloc(block, layout, size) };
        }
        if was && is {
            let (old, new) = (pages(layout.size()), pages(size));
            if new <= old {
                if new < old {
                    unsafe { unmap(block.add(new), old - new) };
                }
                return block;
            }
            if let Some(block) = unsafe { grow(block, old, new) } {
                return block;
            }
        }
        // SAFETY: the same alignment, and whoever asks has checked the size.
        let to = unsafe { Layout::from_size_align_unchecked(size, layout.align()) };
        let new = unsafe { self.alloc(to) };
        if !new.is_null() {
            unsafe {
                new.copy_from_nonoverlapping(block, layout.size().min(size));
                self.dealloc(block, layout);
            }
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_keep_what_is_in_them_however_they_grow_and_shrink() {
        let mut all: Vec<Vec<u8>> = vec![Vec::new(); 4];
        // Below the limit, at it, above it, and back, side by side.
        let sizes = [
            100,
            LARGE - 1,
            LARGE,
            LARGE + 1,
            1 << 20,
            5_000_001,
            20 << 20,
            3 << 20,
            LARGE,
            7,
            LARGE * 3,
        ];
        for size in sizes {
            for (n, block) in all.iter_mut().enumerate() {
                let kept = block.len().min(size);
                block.truncate(size);
                block.shrink_to_fit();
                assert!(block
                    .iter()
                    .enumerate()
                    .all(|(i, b)| *b == (i * 7 + n) as u8));
                block.reserve_exact(size - kept);
                block.extend((kept..size).map(|i| (i * 7 + n) as u8));
            }
        }
        assert!(all.iter().all(|block| block.len() == LARGE * 3));
        let zeros = vec![0u8; 9 << 20];
        assert!(zeros.iter().all(|b| *b == 0));
        // One that has to start at a round address.
        let layout = Layout::from_size_align(LARGE * 2, 1 << 16).unwrap();
        // SAFETY: freed with the layout it was asked for with.
        unsafe {
            let block = std::alloc::alloc(layout);
            assert!(!block.is_null() && block.addr().is_multiple_of(1 << 16));
            std::alloc::dealloc(block, layout);
        }
    }

    #[test]
    fn a_large_block_goes_back_at_once() {
        if !crate::memory::alone("alloc::tests::a_large_block_goes_back_at_once") {
            return;
        }
        let filled = || vec![7u8; 64 << 20];
        drop(filled());
        let before = crate::memory::used();
        let kept = filled();
        assert!(crate::memory::used() > before + (50 << 20));
        drop(kept);
        assert!(crate::memory::used() < before + (8 << 20));
    }
}
