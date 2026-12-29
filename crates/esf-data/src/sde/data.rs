use std::collections::HashMap;
use std::sync::OnceLock;

use super::{SkillIndex, eve};
use crate::Error;
use crate::fold::{fold_case_into, with_folded_case};
use crate::info::{DogmaAttributeMeta, DogmaEffectMeta, DogmaModifier};

struct EffectCache {
    /// `(meta, modifiers_start, modifiers_len)` parallel to `sde.dogma_effects()`.
    entries: Vec<(DogmaEffectMeta, u32, u16)>,
    modifiers: Vec<DogmaModifier>,
}

impl EffectCache {
    fn new(sde: &Sde) -> EffectCache {
        let effects = sde.root().dogma_effects();
        let mut entries = Vec::with_capacity(effects.map_or(0, |v| v.len()));
        let mut modifiers = Vec::new();

        for effect in effects.into_iter().flatten() {
            let start = modifiers.len() as u32;
            let mut aims_at_target = false;
            if let Some(effect_mods) = effect.modifiers() {
                for modifier in effect_mods {
                    let domain = modifier.domain();
                    if matches!(
                        domain,
                        eve::ModifierDomain::Target | eve::ModifierDomain::TargetID
                    ) {
                        aims_at_target = true;
                    }
                    modifiers.push(DogmaModifier {
                        domain,
                        func: modifier.func(),
                        operation: modifier.operation(),
                        skill_type_id: modifier.skill_type_id(),
                        group_id: modifier.group_id(),
                        modifying_attribute_id: modifier.modifying_attribute_id(),
                        modified_attribute_id: modifier.modified_attribute_id(),
                    });
                }
            }
            let len = (modifiers.len() as u32 - start) as u16;

            let mut has_buffs = false;
            if let Some(buffs) = effect.buffs()
                && !buffs.is_empty()
            {
                has_buffs = true;
                if buffs
                    .iter()
                    .any(|buff| buff.domain() == eve::BuffDomain::Target)
                {
                    aims_at_target = true;
                }
            }

            let meta = DogmaEffectMeta {
                effect_category: effect.effect_category(),
                fitting_usage_chance_attribute_id: effect.fitting_usage_chance_attribute_id(),
                resistance_attribute_id: effect.resistance_attribute_id(),
                has_buffs,
                aims_at_target,
            };
            entries.push((meta, start, len));
        }

        modifiers.shrink_to_fit();
        EffectCache { entries, modifiers }
    }
}

/// Names folded to compare case-insensitively, sorted, published first, then lowest id.
struct NameIndex {
    folded: String,
    /// Where each name ends in `folded`, and its id.
    entries: Vec<(u32, i32)>,
}

impl NameIndex {
    fn new<'a>(names: impl Iterator<Item = (&'a str, bool, i32)> + Clone) -> NameIndex {
        let mut count = 0usize;
        let mut raw_len = 0usize;
        for (name, _, _) in names.clone() {
            count += 1;
            raw_len += name.len();
        }
        /* Non-ASCII simple folding rarely changes byte length; add a small slack. */
        let mut raw = String::with_capacity(raw_len + (raw_len >> 6));
        /* Pack `!published` into bit 31 of `end` so each entry is 12 bytes. */
        const UNPUBLISHED_BIT: u32 = 1 << 31;
        const END_MASK: u32 = !UNPUBLISHED_BIT;
        let mut spans: Vec<(u32, u32, i32)> = Vec::with_capacity(count);

        for (name, published, id) in names {
            let start = raw.len() as u32;
            fold_case_into(name, &mut raw);
            let end = raw.len() as u32;
            debug_assert!(end & UNPUBLISHED_BIT == 0);
            let end_and_pub = end | if published { 0 } else { UNPUBLISHED_BIT };
            spans.push((start, end_and_pub, id));
        }

        spans.sort_unstable_by(|a, b| {
            raw[a.0 as usize..(a.1 & END_MASK) as usize]
                .cmp(&raw[b.0 as usize..(b.1 & END_MASK) as usize])
                .then((a.1 & UNPUBLISHED_BIT).cmp(&(b.1 & UNPUBLISHED_BIT)))
                .then(a.2.cmp(&b.2))
        });
        /* `find()` returns the first match (published first, then lowest id),
         * so duplicate folded names after the winner are never returned. */
        spans.dedup_by(|a, b| {
            raw[a.0 as usize..(a.1 & END_MASK) as usize]
                == raw[b.0 as usize..(b.1 & END_MASK) as usize]
        });

        let total_len: usize = spans
            .iter()
            .map(|&(start, end_and_pub, _)| ((end_and_pub & END_MASK) - start) as usize)
            .sum();
        let mut folded = String::with_capacity(total_len);
        let mut entries = Vec::with_capacity(spans.len());
        for (start, end_and_pub, id) in spans {
            let end = end_and_pub & END_MASK;
            folded.push_str(&raw[start as usize..end as usize]);
            entries.push((folded.len() as u32, id));
        }
        NameIndex { folded, entries }
    }

    fn name(&self, index: usize) -> &str {
        let start = index
            .checked_sub(1)
            .map_or(0, |previous| self.entries[previous].0);
        &self.folded[start as usize..self.entries[index].0 as usize]
    }

    fn find(&self, name: &str) -> Option<i32> {
        with_folded_case(name, |wanted| {
            let (mut low, mut high) = (0, self.entries.len());
            while low < high {
                let middle = low + (high - low) / 2;
                if self.name(middle) < wanted {
                    low = middle + 1;
                } else {
                    high = middle;
                }
            }
            (low < self.entries.len() && self.name(low) == wanted).then(|| self.entries[low].1)
        })
    }
}

#[inline]
fn hash_str(s: &str) -> usize {
    const SEED: u64 = 0x517c_c1b7_2722_0a95;
    let mut bytes = s.as_bytes();
    let mut hash: u64 = bytes.len() as u64;
    while bytes.len() >= 8 {
        let chunk = u64::from_ne_bytes(bytes[..8].try_into().unwrap());
        hash = (hash.rotate_left(5) ^ chunk).wrapping_mul(SEED);
        bytes = &bytes[8..];
    }
    if bytes.len() >= 4 {
        let chunk = u32::from_ne_bytes(bytes[..4].try_into().unwrap());
        hash = (hash.rotate_left(5) ^ u64::from(chunk)).wrapping_mul(SEED);
        bytes = &bytes[4..];
    }
    for &byte in bytes {
        hash = (hash.rotate_left(5) ^ u64::from(byte)).wrapping_mul(SEED);
    }
    (hash ^ (hash >> 32)) as usize
}

/// Exact names packed into a single string buffer with a compact open-addressed
/// hash table for O(1) lookup without per-string heap allocations.
struct ExactNameIndex {
    names: String,
    /// Where each name ends in `names`, and its id.
    entries: Vec<(u32, i32)>,
    /// Power-of-two table storing `entry_index + 1` (`0` = empty).
    buckets: Vec<u32>,
}

impl ExactNameIndex {
    fn new<'a>(names: impl Iterator<Item = (&'a str, i32)> + Clone) -> ExactNameIndex {
        let mut count = 0usize;
        let mut total_len = 0usize;
        for (name, _) in names.clone() {
            count += 1;
            total_len += name.len();
        }
        if count == 0 {
            return ExactNameIndex {
                names: String::new(),
                entries: Vec::new(),
                buckets: Vec::new(),
            };
        }

        let bucket_count = (count * 2).next_power_of_two().max(8);
        let mask = bucket_count - 1;
        let mut buffer = String::with_capacity(total_len);
        let mut entries: Vec<(u32, i32)> = Vec::with_capacity(count);
        let mut buckets = vec![0u32; bucket_count];

        for (name, id) in names {
            let mut slot = hash_str(name) & mask;
            loop {
                let stored = buckets[slot];
                if stored == 0 {
                    buffer.push_str(name);
                    entries.push((buffer.len() as u32, id));
                    buckets[slot] = entries.len() as u32;
                    break;
                }
                let index = (stored - 1) as usize;
                let start = index
                    .checked_sub(1)
                    .map_or(0, |previous| entries[previous].0);
                if &buffer[start as usize..entries[index].0 as usize] == name {
                    /* Keep the last entry on duplicate names to match HashMap::insert. */
                    entries[index].1 = id;
                    break;
                }
                slot = (slot + 1) & mask;
            }
        }

        ExactNameIndex {
            names: buffer,
            entries,
            buckets,
        }
    }

    #[inline]
    fn name(&self, index: usize) -> &str {
        let start = index
            .checked_sub(1)
            .map_or(0, |previous| self.entries[previous].0);
        &self.names[start as usize..self.entries[index].0 as usize]
    }

    #[inline]
    fn get(&self, name: &str) -> Option<i32> {
        if self.buckets.is_empty() {
            return None;
        }
        let mask = self.buckets.len() - 1;
        let mut slot = hash_str(name) & mask;
        loop {
            let stored = self.buckets[slot];
            if stored == 0 {
                return None;
            }
            let index = (stored - 1) as usize;
            if self.name(index) == name {
                return Some(self.entries[index].1);
            }
            slot = (slot + 1) & mask;
        }
    }
}

/// Upper bound (exclusive) for the dense O(1) type-id table. Covers >95% of
/// EVE types (including ships, skills, modules, charges, drones, fighters,
/// implants and boosters) while keeping memory bounded when sparse high ids
/// exist.
const DENSE_TYPE_ID_LIMIT: i32 = 100_000;

/// The position of each type in the flatbuffer vector, by type id.
struct TypeIndex {
    /// `u32::MAX` where no type has that id.
    dense: Vec<u32>,
    /// Sorted `(type_id, position)` for ids outside `0..DENSE_TYPE_ID_LIMIT`.
    sparse: Vec<(i32, u32)>,
}

impl TypeIndex {
    fn new(ids: impl Iterator<Item = i32> + Clone) -> TypeIndex {
        let mut max_dense: Option<usize> = None;
        let mut sparse_count = 0usize;
        for id in ids.clone() {
            if (0..DENSE_TYPE_ID_LIMIT).contains(&id) {
                let offset = id as usize;
                max_dense = Some(max_dense.map_or(offset, |max| max.max(offset)));
            } else {
                sparse_count += 1;
            }
        }

        let mut dense = match max_dense {
            Some(max) => vec![u32::MAX; max + 1],
            None => Vec::new(),
        };
        let mut sparse = Vec::with_capacity(sparse_count);
        for (position, id) in ids.enumerate() {
            if (0..DENSE_TYPE_ID_LIMIT).contains(&id) {
                dense[id as usize] = position as u32;
            } else {
                sparse.push((id, position as u32));
            }
        }
        if !sparse.is_sorted_by_key(|&(id, _)| id) {
            sparse.sort_unstable_by_key(|&(id, _)| id);
        }
        TypeIndex { dense, sparse }
    }

    #[inline]
    fn get(&self, id: i32) -> Option<usize> {
        if (0..DENSE_TYPE_ID_LIMIT).contains(&id) {
            let position = *self.dense.get(id as usize)?;
            return (position != u32::MAX).then_some(position as usize);
        }
        self.sparse
            .binary_search_by_key(&id, |&(entry_id, _)| entry_id)
            .ok()
            .map(|index| self.sparse[index].1 as usize)
    }
}

/// The position of each entry in a vector, by id.
struct IdIndex {
    first: i32,
    /// `u32::MAX` where no entry has that id.
    positions: Vec<u32>,
}

impl IdIndex {
    fn new(ids: impl Iterator<Item = i32> + Clone) -> IdIndex {
        let mut min_id = i32::MAX;
        let mut max_id = i32::MIN;
        for id in ids.clone() {
            min_id = min_id.min(id);
            max_id = max_id.max(id);
        }
        if min_id > max_id {
            return IdIndex {
                first: 0,
                positions: Vec::new(),
            };
        }

        let span = max_id.abs_diff(min_id) as usize + 1;
        let mut positions = vec![u32::MAX; span];
        for (position, id) in ids.enumerate() {
            positions[id.abs_diff(min_id) as usize] = position as u32;
        }
        IdIndex {
            first: min_id,
            positions,
        }
    }

    #[inline]
    fn get(&self, id: i32) -> Option<usize> {
        let offset = usize::try_from(id.checked_sub(self.first)?).ok()?;
        let position = *self.positions.get(offset)?;
        (position != u32::MAX).then_some(position as usize)
    }
}

/// The lowest major version of `sde.dat` this crate reads.
pub const MIN_SDE_VERSION: i32 = 16;

/// Reader for `sde.dat`, everything needed to calculate a fit.
///
/// It reads straight from the bytes it holds, without copying them out.
pub struct Sde {
    bytes: Vec<u8>,
    attribute_ids: ExactNameIndex,
    type_positions: TypeIndex,
    attribute_positions: IdIndex,
    effect_positions: IdIndex,
    /// Built on first use: only an import looks a name up.
    type_names: OnceLock<NameIndex>,
    attribute_names: OnceLock<NameIndex>,
    base_mutaplasmids: OnceLock<HashMap<i32, Vec<i32>>>,
    /// Built on first use: compact pre-decoded dogma attribute metadata.
    attribute_meta: OnceLock<Vec<DogmaAttributeMeta>>,
    /// Built on first use: compact pre-decoded dogma effect metadata and modifiers.
    effect_cache: OnceLock<EffectCache>,
    /// Built on first use: inverted index of skill modifier targets and prerequisites.
    skill_index: OnceLock<SkillIndex>,
}

impl Sde {
    /// Check the bytes are a valid SDE, and index the types, attributes and effects.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidSde`] if the bytes are not an SDE, and
    /// [`Error::SdeTooOld`] if it is older than [`MIN_SDE_VERSION`].
    pub fn new(bytes: Vec<u8>) -> Result<Sde, Error> {
        let sde = eve::root_as_sde(&bytes).map_err(Error::InvalidSde)?;
        if sde.major_version() < MIN_SDE_VERSION {
            return Err(Error::SdeTooOld {
                found: sde.major_version(),
                needed: MIN_SDE_VERSION,
            });
        }

        let attribute_ids = ExactNameIndex::new(
            sde.dogma_attributes()
                .into_iter()
                .flatten()
                .map(|attribute| (attribute.name(), attribute.id())),
        );
        let type_positions =
            TypeIndex::new(sde.types().into_iter().flatten().map(|r#type| r#type.id()));
        let attribute_positions = IdIndex::new(
            sde.dogma_attributes()
                .into_iter()
                .flatten()
                .map(|attribute| attribute.id()),
        );
        let effect_positions = IdIndex::new(
            sde.dogma_effects()
                .into_iter()
                .flatten()
                .map(|effect| effect.id()),
        );

        Ok(Sde {
            bytes,
            attribute_ids,
            type_positions,
            attribute_positions,
            effect_positions,
            type_names: OnceLock::new(),
            attribute_names: OnceLock::new(),
            base_mutaplasmids: OnceLock::new(),
            attribute_meta: OnceLock::new(),
            effect_cache: OnceLock::new(),
            skill_index: OnceLock::new(),
        })
    }

    /// The root of the flatbuffer.
    #[inline]
    pub fn root(&self) -> eve::Sde<'_> {
        // SAFETY: `new` verified these bytes, and nothing changes them after.
        unsafe { eve::root_as_sde_unchecked(&self.bytes) }
    }

    /// The EVE build the data was exported from.
    pub fn build_number(&self) -> i32 {
        self.root().build_number()
    }

    /// Every type, lowest id first.
    pub fn types(&self) -> impl Iterator<Item = eve::Type<'_>> {
        self.root().types().into_iter().flatten()
    }

    /// A type by id.
    #[inline]
    pub fn get_type(&self, type_id: i32) -> Option<eve::Type<'_>> {
        let position = self.type_positions.get(type_id)?;
        Some(self.root().types()?.get(position))
    }

    /// An attribute by id.
    #[inline]
    pub fn get_dogma_attribute(&self, attribute_id: i32) -> Option<eve::DogmaAttribute<'_>> {
        let position = self.attribute_positions.get(attribute_id)?;
        Some(self.root().dogma_attributes()?.get(position))
    }

    #[cold]
    #[inline(never)]
    fn init_attribute_meta(&self) -> Vec<DogmaAttributeMeta> {
        self.root()
            .dogma_attributes()
            .into_iter()
            .flatten()
            .map(|attribute| DogmaAttributeMeta {
                default_value: attribute.default_value_f64(),
                min_attribute_id: attribute.min_attribute_id(),
                max_attribute_id: attribute.max_attribute_id(),
                high_is_good: attribute.high_is_good(),
                stackable: attribute.stackable(),
            })
            .collect()
    }

    /// Pre-decoded metadata for an attribute by id.
    #[inline]
    pub fn get_dogma_attribute_meta(&self, attribute_id: i32) -> Option<DogmaAttributeMeta> {
        let position = self.attribute_positions.get(attribute_id)?;
        let meta = match self.attribute_meta.get() {
            Some(meta) => meta,
            None => self
                .attribute_meta
                .get_or_init(|| self.init_attribute_meta()),
        };
        meta.get(position).copied()
    }

    #[cold]
    #[inline(never)]
    fn init_skill_index(&self) -> SkillIndex {
        SkillIndex::new(self)
    }

    /// Pre-indexed skill modifier targets and prerequisites.
    #[inline]
    pub fn skill_index(&self) -> &SkillIndex {
        match self.skill_index.get() {
            Some(index) => index,
            None => self.skill_index.get_or_init(|| self.init_skill_index()),
        }
    }

    /// An effect by id.
    #[inline]
    pub fn get_dogma_effect(&self, effect_id: i32) -> Option<eve::DogmaEffect<'_>> {
        let position = self.effect_positions.get(effect_id)?;
        Some(self.root().dogma_effects()?.get(position))
    }

    #[cold]
    #[inline(never)]
    fn init_effect_cache(&self) -> EffectCache {
        EffectCache::new(self)
    }

    /// Pre-decoded metadata and modifiers for an effect by id.
    #[inline]
    pub fn get_dogma_effect_meta(
        &self,
        effect_id: i32,
    ) -> Option<(DogmaEffectMeta, &[DogmaModifier])> {
        let position = self.effect_positions.get(effect_id)?;
        let cache = match self.effect_cache.get() {
            Some(cache) => cache,
            None => self.effect_cache.get_or_init(|| self.init_effect_cache()),
        };
        let &(meta, start, len) = cache.entries.get(position)?;
        let start = start as usize;
        Some((meta, &cache.modifiers[start..start + usize::from(len)]))
    }

    /// A buff by id.
    pub fn get_dbuff_collection(&self, buff_id: i32) -> Option<eve::DbuffCollection<'_>> {
        self.root()
            .dbuff_collections()?
            .lookup_by_key(buff_id, |entry, key| entry.key_compare_with_value(*key))
    }

    /// Every mutaplasmid, lowest type id first.
    pub fn mutaplasmids(&self) -> impl Iterator<Item = eve::Mutaplasmid<'_>> {
        self.root().mutaplasmids().into_iter().flatten()
    }

    /// The type ids of the mutaplasmids that apply to `base`, lowest first.
    pub fn mutaplasmids_of(&self, base: i32) -> &[i32] {
        let base_mutaplasmids = self.base_mutaplasmids.get_or_init(|| {
            let mut base_mutaplasmids: HashMap<i32, Vec<i32>> = HashMap::new();
            for mutaplasmid in self.mutaplasmids() {
                let bases = mutaplasmid
                    .mappings()
                    .into_iter()
                    .flatten()
                    .flat_map(|mapping| mapping.applicable_type_ids().into_iter().flatten());
                for base in bases {
                    let mutaplasmids = base_mutaplasmids.entry(base).or_default();
                    if mutaplasmids.last() != Some(&mutaplasmid.id()) {
                        mutaplasmids.push(mutaplasmid.id());
                    }
                }
            }
            base_mutaplasmids
        });
        base_mutaplasmids.get(&base).map_or(&[], Vec::as_slice)
    }

    /// A mutaplasmid by its type id.
    pub fn get_mutaplasmid(&self, type_id: i32) -> Option<eve::Mutaplasmid<'_>> {
        self.root()
            .mutaplasmids()?
            .lookup_by_key(type_id, |entry, key| entry.key_compare_with_value(*key))
    }

    /// The id of the attribute with exactly this name, like `"cycleTime"`.
    #[inline]
    pub fn attribute_name_to_id(&self, name: &str) -> Option<i32> {
        self.attribute_ids.get(name)
    }

    /// Look a type up by its English name. Several types can share one; this
    /// prefers a published type, then the lowest id.
    pub fn type_name_to_id(&self, name: &str) -> Option<i32> {
        self.type_names
            .get_or_init(|| {
                NameIndex::new(
                    self.root()
                        .types()
                        .into_iter()
                        .flatten()
                        .map(|r#type| (r#type.name(), r#type.published(), r#type.id())),
                )
            })
            .find(name)
    }

    /// Look an attribute up by its name ignoring case; published first, then lowest id.
    pub fn attribute_name_to_id_ignoring_case(&self, name: &str) -> Option<i32> {
        self.attribute_names
            .get_or_init(|| {
                NameIndex::new(
                    self.root()
                        .dogma_attributes()
                        .into_iter()
                        .flatten()
                        .map(|attribute| (attribute.name(), attribute.published(), attribute.id())),
                )
            })
            .find(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sde_bytes(major_version: i32) -> Vec<u8> {
        let mut builder = flatbuffers::FlatBufferBuilder::new();
        let sde = eve::Sde::create(
            &mut builder,
            &eve::SdeArgs {
                major_version,
                ..Default::default()
            },
        );
        eve::finish_sde_buffer(&mut builder, sde);
        builder.finished_data().to_vec()
    }

    #[test]
    fn rejects_an_sde_too_old() {
        let bytes = sde_bytes(MIN_SDE_VERSION - 1);
        assert_eq!(
            Sde::new(bytes).err(),
            Some(Error::SdeTooOld {
                found: MIN_SDE_VERSION - 1,
                needed: MIN_SDE_VERSION,
            })
        );
    }

    #[test]
    fn accepts_an_sde_new_enough() {
        assert!(Sde::new(sde_bytes(MIN_SDE_VERSION)).is_ok());
        assert!(Sde::new(sde_bytes(MIN_SDE_VERSION + 1)).is_ok());
    }

    #[test]
    fn exact_name_index_last_wins_and_handles_empty() {
        let empty = ExactNameIndex::new(std::iter::empty());
        assert_eq!(empty.get("anything"), None);

        let index = ExactNameIndex::new(
            [
                ("alpha", 1),
                ("beta", 2),
                ("alpha", 3),
                ("longerAttributeName", 4),
            ]
            .into_iter(),
        );
        assert_eq!(index.get("alpha"), Some(3));
        assert_eq!(index.get("beta"), Some(2));
        assert_eq!(index.get("longerAttributeName"), Some(4));
        assert_eq!(index.get("missing"), None);
    }
}
