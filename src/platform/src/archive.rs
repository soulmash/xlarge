//! A zip entry read under the limits that refuse a decompression bomb.
//!
//! A compressed archive is small on the wire and can unpack to gigabytes. The
//! limits here are the ones a spreadsheet reader keeps: one entry, all entries
//! and the entry count each have a ceiling, and an entry is read through
//! [`Read::take`] so a header that lies about its size is stopped at the same
//! ceiling. The readers in the platform and in the modules share this one
//! helper rather than copying the rule.

use std::io::Read;

/// The most bytes one entry may unpack to.
pub const MOST_ENTRY_BYTES: u64 = 16 * 1_048_576;
/// The most bytes all entries of one archive may unpack to together.
pub const MOST_TOTAL_BYTES: u64 = 64 * 1_048_576;
/// The most entries one archive may hold.
pub const MOST_ENTRIES: usize = 128;

/// Why an archive was refused or an entry could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// One entry would unpack past [`MOST_ENTRY_BYTES`].
    Entry,
    /// The entries together would unpack past [`MOST_TOTAL_BYTES`].
    Total,
    /// The archive holds more than [`MOST_ENTRIES`] entries.
    Entries,
    /// The compressed bytes could not be read.
    Unreadable,
}

/// The bytes one archive has unpacked so far, and the ceiling they share.
///
/// A caller makes one per archive, checks the entry count with
/// [`Budget::entries`], and passes every entry through [`Budget::read`].
#[derive(Debug, Default, Clone, Copy)]
pub struct Budget {
    spent: u64,
}

impl Budget {
    pub fn new() -> Self {
        Self::default()
    }

    /// How many bytes have been taken from this archive so far.
    pub fn spent(&self) -> u64 {
        self.spent
    }

    /// Refuse an archive with more entries than the ceiling.
    pub fn entries(&self, count: usize) -> Result<(), Refusal> {
        if count > MOST_ENTRIES {
            Err(Refusal::Entries)
        } else {
            Ok(())
        }
    }

    /// Read one entry, refusing a declared size over the entry ceiling, a
    /// total over the archive ceiling, or bytes that grow past the declared
    /// size while they are read.
    pub fn read<R: Read>(&mut self, entry: &mut R, declared: u64) -> Result<Vec<u8>, Refusal> {
        if declared > MOST_ENTRY_BYTES {
            return Err(Refusal::Entry);
        }
        if self.spent.saturating_add(declared) > MOST_TOTAL_BYTES {
            return Err(Refusal::Total);
        }
        // Reserve only a small room up front: a header may claim a size the
        // entry does not have, and the whole point is not to trust it.
        let mut bytes = Vec::with_capacity(declared.min(1_048_576) as usize);
        Read::take(entry, MOST_ENTRY_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| Refusal::Unreadable)?;
        if bytes.len() as u64 > MOST_ENTRY_BYTES {
            return Err(Refusal::Entry);
        }
        self.spent = self.spent.saturating_add(bytes.len() as u64);
        if self.spent > MOST_TOTAL_BYTES {
            return Err(Refusal::Total);
        }
        Ok(bytes)
    }
}
