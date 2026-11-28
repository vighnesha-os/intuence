//! Merkle-SHA256-4K (ONBF §4.6), with the errata's G2 (a node's `L` is the level it produces), G3
//! (`levels` is the top hash's level), R1 (the 13-byte domain string), R2 (padding hashed as part
//! of each block) and R3 (the store's order).

use crate::sha2::sha256;

/// The size of a data block and of a hash block.
pub const BLOCK: usize = 4096;
/// Hashes in one hash block.
const FANOUT: usize = BLOCK / 32;

/// The tree over one section's content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tree {
    pub root: [u8; 32],
    /// The top hash's level (G3): 0 for empty content or one data block.
    pub levels: u8,
    /// Hash blocks in the store.
    pub blocks: u64,
    /// The MERKLE section's content: every hash block, highest level first and ascending within
    /// a level (§4.6 step 4; R3).
    pub store: Vec<u8>,
}

/// `(levels, hash blocks)` of the tree over `n` bytes, without hashing.
pub fn shape(n: u64) -> (u8, u64) {
    let mut count = n.div_ceil(BLOCK as u64);
    let (mut levels, mut blocks) = (0u8, 0u64);
    while count > 1 {
        count = count.div_ceil(FANOUT as u64);
        blocks = blocks.saturating_add(count);
        levels = levels.saturating_add(1);
    }
    (levels, blocks)
}

/// The tree over `content`.
pub fn tree(content: &[u8]) -> Tree {
    // Step 1: leaves, the last block zero-padded (R2).
    let mut hashes: Vec<[u8; 32]> = Vec::new();
    for (i, chunk) in content.chunks(BLOCK).enumerate() {
        let mut block = [0u8; BLOCK];
        if let Some(dst) = block.get_mut(..chunk.len()) {
            dst.copy_from_slice(chunk);
        }
        hashes.push(sha256(&[&[0x00], &(i as u64).to_le_bytes(), &block]));
    }
    // Step 2: pack 128 hashes to a hash block, a level at a time, until one hash is left.
    let mut levels = 0u8;
    let mut stored: Vec<Vec<u8>> = Vec::new();
    while hashes.len() > 1 {
        levels = levels.saturating_add(1);
        let mut next = Vec::new();
        let mut level_bytes = Vec::new();
        for (j, group) in hashes.chunks(FANOUT).enumerate() {
            let mut block = [0u8; BLOCK];
            for (slot, h) in block.as_chunks_mut::<32>().0.iter_mut().zip(group) {
                *slot = *h;
            }
            next.push(sha256(&[
                &[0x01],
                &[levels],
                &(j as u64).to_le_bytes(),
                &block,
            ]));
            level_bytes.extend_from_slice(&block);
        }
        stored.push(level_bytes);
        hashes = next;
    }
    // Step 3: the root; for empty content the top is 32 zero bytes.
    let top = hashes.first().copied().unwrap_or([0u8; 32]);
    let size = content.len() as u64;
    let root = sha256(&[b"ONBF-MERKLE-1", &size.to_le_bytes(), &[levels], &top]);
    // Step 4: highest level first.
    let store: Vec<u8> = stored.into_iter().rev().flatten().collect();
    let blocks = (store.len() / BLOCK) as u64;
    Tree {
        root,
        levels,
        blocks,
        store,
    }
}
