//! SecurePlan CAD's entity admission limit (DSK-01), checked by the loader
//! on every drawing it reads. The application's `secureplan::import`
//! re-exports it.

/// DSK-01: at least 1,200,000 expanded entities and block nesting depth 32.
pub const MAX_EXPANDED_ENTITIES: u64 = 1_200_000;
pub const MAX_BLOCK_DEPTH: usize = 32;

/// DSK-01 admission: count the entities `doc` expands to through block
/// references (MINSERT rows and columns included) and its block nesting
/// depth, and refuse a drawing over the limits with a clear message instead
/// of running out of memory.
pub fn admit(doc: &document::CadDocument) -> Result<(), String> {
    use document::EntityType;
    use std::collections::HashMap;
    // Per block record: its direct entity count and the blocks it inserts.
    type Blocks = HashMap<document::Handle, (u64, Vec<(String, u64)>)>;
    let mut blocks: Blocks = HashMap::new();
    for entity in doc.entities() {
        let slot = blocks.entry(entity.common().owner_handle).or_default();
        slot.0 += 1;
        if let EntityType::Insert(insert) = entity {
            let copies = u64::from(insert.column_count.max(1)) * u64::from(insert.row_count.max(1));
            slot.1.push((insert.block_name.clone(), copies));
        }
    }
    let by_name: HashMap<String, document::Handle> =
        doc.block_records.iter().map(|record| (record.name.to_ascii_uppercase(), record.handle)).collect();
    let too_many = || {
        format!(
            "The drawing expands to more than {} entities, the most SecurePlan CAD opens. Split it or purge unused content, then try again.",
            MAX_EXPANDED_ENTITIES
        )
    };
    let too_deep = || format!("The drawing nests blocks more than {MAX_BLOCK_DEPTH} deep, the most SecurePlan CAD opens.");

    // (expanded count, nesting depth) of each block, memoised.
    let mut memo: HashMap<document::Handle, (u64, usize)> = HashMap::new();
    fn expand(
        block: document::Handle,
        stack: &mut Vec<document::Handle>,
        blocks: &Blocks,
        by_name: &HashMap<String, document::Handle>,
        memo: &mut HashMap<document::Handle, (u64, usize)>,
    ) -> Result<(u64, usize), bool> {
        if let Some(done) = memo.get(&block) {
            return Ok(*done);
        }
        // A block that contains itself, or nesting beyond the limit.
        if stack.contains(&block) || stack.len() > MAX_BLOCK_DEPTH {
            return Err(false);
        }
        stack.push(block);
        let (direct, children) = blocks.get(&block).cloned().unwrap_or_default();
        let mut count = direct;
        let mut depth = 0;
        for (name, copies) in children {
            let Some(child) = by_name.get(&name.to_ascii_uppercase()) else { continue };
            let (inner, inner_depth) = expand(*child, stack, blocks, by_name, memo)?;
            count = count.saturating_add(copies.saturating_mul(inner));
            depth = depth.max(inner_depth + 1);
            if count > MAX_EXPANDED_ENTITIES {
                stack.pop();
                return Err(true);
            }
        }
        stack.pop();
        memo.insert(block, (count, depth));
        Ok((count, depth))
    }

    let mut total: u64 = 0;
    for record in doc.block_records.iter() {
        let name = record.name.to_ascii_uppercase();
        if !(name.starts_with("*MODEL_SPACE") || name.starts_with("*PAPER_SPACE")) {
            continue;
        }
        let (count, depth) = expand(record.handle, &mut Vec::new(), &blocks, &by_name, &mut memo)
            .map_err(|too_large| if too_large { too_many() } else { too_deep() })?;
        if depth > MAX_BLOCK_DEPTH {
            return Err(too_deep());
        }
        total = total.saturating_add(count);
        if total > MAX_EXPANDED_ENTITIES {
            return Err(too_many());
        }
    }
    Ok(())
}
