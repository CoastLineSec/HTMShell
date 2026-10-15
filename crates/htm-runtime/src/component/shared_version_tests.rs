use super::*;

#[test]
fn semantic_ropes_share_literal_payloads_without_materializing_each_version() {
    let literal = Arc::new(ComponentInputValue::String("x".repeat(4_000)));
    let weak = Arc::downgrade(&literal);
    let versions: Vec<_> = (0..4_096)
        .map(|index| {
            let mut builder = SemanticVersionBuilder::new("test;");
            builder.field(&index.to_string());
            builder.value(&literal);
            builder.finish().unwrap()
        })
        .collect();
    assert!(versions.iter().all(|version| !version.is_materialized()));
    let metadata_bytes: usize = versions
        .iter()
        .flat_map(|version| &version.0.parts)
        .map(|part| match part {
            Part::Text(value) => value.len(),
            _ => 0,
        })
        .sum();
    assert!(metadata_bytes < 4_096 * 128);
    for version in &versions {
        assert!(
            version
                .0
                .parts
                .iter()
                .any(|part| matches!(part, Part::Value(value) if Arc::ptr_eq(value, &literal)))
        );
    }
    assert_eq!(Arc::strong_count(&literal), 4_097);
    drop(literal);
    drop(versions);
    assert!(weak.upgrade().is_none());
}

#[test]
fn semantic_ropes_compare_exact_bytes_across_segmentation_and_hash_collisions() {
    use std::collections::{HashMap, hash_map::DefaultHasher};
    use std::hash::BuildHasherDefault;
    let literal = Arc::new(ComponentInputValue::String("same".to_owned()));
    let mut first = SemanticVersionBuilder::new("test;");
    first.value(&literal);
    let first = first.finish().unwrap();
    let mut second = SemanticVersionBuilder::new("test;");
    second.field("same");
    let second = second.finish().unwrap();
    assert_eq!(first, second);
    assert_eq!(first.cmp(&second), Ordering::Equal);
    let hash = |version: &SharedSemanticVersion| {
        let mut hasher = DefaultHasher::new();
        version.hash(&mut hasher);
        hasher.finish()
    };
    assert_eq!(hash(&first), hash(&second));
    assert_eq!(first.as_str(), "test;4:same");
    assert_eq!(first.byte_len(), first.as_str().len());
    #[derive(Default)]
    struct CollisionHasher;
    impl Hasher for CollisionHasher {
        fn write(&mut self, _: &[u8]) {}
        fn finish(&self) -> u64 {
            0
        }
    }
    let mut third = SemanticVersionBuilder::new("test;");
    third.field("else");
    let third = third.finish().unwrap();
    // The memoized string is ignored by Eq, Ord and Hash; logical key bytes never mutate.
    #[allow(clippy::mutable_key_type)]
    let mut map: HashMap<_, _, BuildHasherDefault<CollisionHasher>> = HashMap::default();
    map.insert(first.clone(), "same");
    map.insert(third.clone(), "else");
    assert_eq!(map.len(), 2);
    assert_eq!(map.get(&second), Some(&"same"));
    assert_eq!(map.get(&third), Some(&"else"));
    let mut parent = SemanticVersionBuilder::new("parent;");
    parent.version(&third);
    let parent = parent.finish().unwrap();
    assert_eq!(parent.as_str(), "parent;11:test;4:else");
    assert!(!third.is_materialized());
}

#[test]
fn semantic_version_length_overflow_returns_a_typed_error_without_allocating_payload() {
    let mut builder = SemanticVersionBuilder::new("test;");
    builder.byte_len = Some(usize::MAX);
    builder.field("x");
    assert_eq!(
        builder.finish().unwrap_err().kind(),
        PackageErrorKind::ComponentInputSemanticVersionLimit
    );
}

#[test]
fn semantic_version_exact_cap_and_one_over_are_checked_without_flattening() {
    let mut version = SemanticVersionBuilder::new("x").finish().unwrap();
    for _ in 0..28 {
        let mut builder = SemanticVersionBuilder::new("");
        // A tiny shared DAG represents repeated UTF-8 bytes without allocating
        // or flattening the 256 MiB logical stream in this boundary model.
        builder.add_len(version.byte_len());
        builder.parts.push(Part::Version(version.clone()));
        builder.add_len(version.byte_len());
        builder.parts.push(Part::Version(version));
        version = builder.finish().unwrap();
    }
    assert_eq!(version.byte_len() as u64, MAX_CANDIDATE_BYTES);
    assert!(!version.is_materialized());
    let mut one_over = SemanticVersionBuilder::new("x");
    one_over.add_len(version.byte_len());
    one_over.parts.push(Part::Version(version));
    assert_eq!(
        one_over.finish().unwrap_err().kind(),
        PackageErrorKind::ComponentInputSemanticVersionLimit
    );
}
