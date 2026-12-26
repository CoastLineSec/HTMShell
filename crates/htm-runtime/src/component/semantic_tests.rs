use super::*;

#[test]
fn structural_documents_skip_paint_styles_and_system_font_discovery() {
    let first = structural_document_config("htm-local://package/root/index.html");
    assert!(first.ua_stylesheets.as_ref().is_some_and(Vec::is_empty));
    let mut fonts = first
        .font_ctx
        .expect("avoid Blitz's default system discovery");
    assert_eq!(fonts.collection.family_names().count(), 1);
    let other = structural_document_config("htm-local://diagnostic/root.html");
    assert_eq!(
        other.base_url.as_deref(),
        Some("htm-local://diagnostic/root.html")
    );
    assert_eq!(other.font_ctx.unwrap().collection.family_names().count(), 1);
}

fn attributes(values: &[(&str, &str)]) -> Vec<Attribute> {
    values
        .iter()
        .map(|(name, value)| Attribute {
            name: QualName::new(None, ns!(), (*name).into()),
            value: (*value).to_owned(),
        })
        .collect()
}

fn versions(node: UnresolvedTemplateNode) -> (String, String) {
    let resolved = match node.clone() {
        UnresolvedTemplateNode::Element {
            name,
            attributes,
            children,
            source_ordinal,
        } => {
            assert!(children.is_empty());
            ComponentTemplateNode::Element {
                name,
                attributes,
                children: Arc::from([]),
                source_ordinal,
            }
        }
        UnresolvedTemplateNode::ResourceImage {
            name,
            attributes,
            source_ordinal,
        } => ComponentTemplateNode::ResourceImage {
            name,
            attributes,
            source_ordinal,
        },
        UnresolvedTemplateNode::InputResourceImage {
            input,
            attributes,
            source_ordinal,
        } => ComponentTemplateNode::InputResourceImage {
            input,
            attributes,
            source_ordinal,
        },
        UnresolvedTemplateNode::InputConsumer {
            name,
            attributes,
            children,
            consumer_kind,
            input,
            value_format,
            source_ordinal,
        } => {
            assert!(children.is_empty());
            ComponentTemplateNode::InputConsumer {
                name,
                attributes,
                children: Arc::from([]),
                consumer_kind,
                input,
                value_format,
                source_ordinal,
            }
        }
        _ => unreachable!("test constructs leaf elements and consumers only"),
    };
    let mut unresolved_version = String::new();
    serialize_unresolved_nodes(
        &[node],
        &mut ComponentSemanticEncoder::new(&mut unresolved_version),
    );
    let mut resolved_version = String::new();
    serialize_component_nodes(
        &[resolved],
        &mut ComponentSemanticEncoder::new(&mut resolved_version),
    );
    assert_eq!(
        unresolved_version, resolved_version,
        "common nodes must use the same framing in both stages"
    );
    (unresolved_version, resolved_version)
}

fn consumer() -> UnresolvedTemplateNode {
    UnresolvedTemplateNode::InputConsumer {
        name: QualName::new(None, ns!(html), "span".into()),
        attributes: attributes(&[("class", "red"), ("style", "color:red")]),
        children: Vec::new(),
        consumer_kind: ComponentInputConsumerKind::StateText,
        input: ComponentInputName::parse("label").unwrap(),
        value_format: StateValueFormat::Raw,
        source_ordinal: 1,
    }
}

#[test]
fn slot_versions_include_consumer_tag_attributes_projection_input_and_format() {
    let original = versions(consumer());
    for change in 0..6 {
        let mut node = consumer();
        let UnresolvedTemplateNode::InputConsumer {
            name,
            attributes,
            consumer_kind,
            input,
            value_format,
            ..
        } = &mut node
        else {
            unreachable!()
        };
        match change {
            0 => name.local = "strong".into(),
            1 => attributes[0].value = "blue".to_owned(),
            2 => attributes[1].value = "color:blue".to_owned(),
            3 => *consumer_kind = ComponentInputConsumerKind::StateValue,
            4 => *input = ComponentInputName::parse("other").unwrap(),
            5 => *value_format = StateValueFormat::Percent,
            _ => unreachable!(),
        }
        assert_ne!(versions(node), original, "omitted semantic change {change}");
    }
}

#[test]
fn every_attribute_bearing_node_frames_values_and_preserves_qualified_names() {
    let collision_a = attributes(&[("class", "a:title=b")]);
    let collision_b = attributes(&[("class", "a"), ("title", "b")]);
    for role in 0..4 {
        let make = |attributes| match role {
            0 => UnresolvedTemplateNode::Element {
                name: QualName::new(None, ns!(html), "div".into()),
                attributes,
                children: Vec::new(),
                source_ordinal: 1,
            },
            1 => UnresolvedTemplateNode::ResourceImage {
                name: ComponentResourceName::parse("icon").unwrap(),
                attributes,
                source_ordinal: 1,
            },
            2 => UnresolvedTemplateNode::InputResourceImage {
                input: ComponentInputName::parse("icon").unwrap(),
                attributes,
                source_ordinal: 1,
            },
            3 => {
                let mut node = consumer();
                let UnresolvedTemplateNode::InputConsumer {
                    attributes: target, ..
                } = &mut node
                else {
                    unreachable!()
                };
                *target = attributes;
                node
            }
            _ => unreachable!(),
        };
        assert_ne!(
            versions(make(collision_a.clone())),
            versions(make(collision_b.clone()))
        );
        let mut reordered = collision_b.clone();
        reordered.reverse();
        assert_eq!(
            versions(make(collision_b.clone())),
            versions(make(reordered))
        );
    }
    let mut svg = consumer();
    let UnresolvedTemplateNode::InputConsumer { name, .. } = &mut svg else {
        unreachable!()
    };
    name.ns = ns!(svg);
    assert_ne!(versions(consumer()), versions(svg));
}

#[test]
fn input_binding_versions_frame_literal_delimiters_and_reference_constraints() {
    let literal = |name, value: &str| ComponentInputBinding {
        declaration: ComponentInputDeclaration::new(
            ComponentInputName::parse(name).unwrap(),
            ComponentInputType::String,
            true,
            None,
            None,
            None,
        ),
        value: ComponentInputBindingValue::Literal(Arc::new(ComponentInputValue::String(
            value.to_owned(),
        ))),
        provenance: ComponentInputProvenance::Supplied,
    };
    let left = ComponentInputBindings::new(vec![
        literal("a", "x;b:string::literal:y"),
        literal("b", "z"),
    ])
    .unwrap();
    let right = ComponentInputBindings::new(vec![
        literal("a", "x"),
        literal("b", "y;b:string::literal:z"),
    ])
    .unwrap();
    assert_ne!(left.version(), right.version());

    let state = |value_type| {
        ComponentInputBindings::new(vec![ComponentInputBinding {
            declaration: ComponentInputDeclaration::new(
                ComponentInputName::parse("state-value").unwrap(),
                ComponentInputType::StateReference,
                true,
                None,
                None,
                Some(value_type),
            ),
            value: ComponentInputBindingValue::ForwardedState {
                input: ComponentInputName::parse("value").unwrap(),
            },
            provenance: ComponentInputProvenance::Supplied,
        }])
        .unwrap()
    };
    assert_ne!(
        state(ComponentStateValueType::String).version(),
        state(ComponentStateValueType::Token).version()
    );
    let resource = |kinds| {
        ComponentInputBindings::new(vec![ComponentInputBinding {
            declaration: ComponentInputDeclaration::new(
                ComponentInputName::parse("icon").unwrap(),
                ComponentInputType::ResourceReference,
                true,
                None,
                Some(ComponentResourceKindSet::new(kinds)),
                None,
            ),
            value: ComponentInputBindingValue::ForwardedResource {
                input: ComponentInputName::parse("source").unwrap(),
            },
            provenance: ComponentInputProvenance::Supplied,
        }])
        .unwrap()
    };
    assert_ne!(
        resource(vec![ComponentResourceKind::Raster]).version(),
        resource(vec![ComponentResourceKind::Svg]).version()
    );
    assert_eq!(
        resource(vec![
            ComponentResourceKind::Raster,
            ComponentResourceKind::Svg
        ])
        .version(),
        resource(vec![
            ComponentResourceKind::Svg,
            ComponentResourceKind::Raster
        ])
        .version()
    );
}

#[test]
fn node_lists_frame_text_boundaries_and_preserve_child_order() {
    let encode = |values: &[&str]| {
        let nodes: Vec<_> = values
            .iter()
            .enumerate()
            .map(|(ordinal, value)| UnresolvedTemplateNode::Text {
                value: (*value).to_owned(),
                source_ordinal: ordinal as u32,
            })
            .collect();
        let mut result = String::new();
        serialize_unresolved_nodes(&nodes, &mut ComponentSemanticEncoder::new(&mut result));
        result
    };
    assert_ne!(encode(&["a", "b"]), encode(&["ab"]));
    assert_ne!(encode(&["first", "second"]), encode(&["second", "first"]));
    assert_eq!(encode(&["unicode: ✦;:"]), encode(&["unicode: ✦;:"]));
}

#[test]
fn nested_use_versions_frame_raw_assignments_and_normalize_attribute_order() {
    let encode = |supplied: &[(&str, &str)]| {
        let node = UnresolvedTemplateNode::Use {
            site: None,
            reference: ComponentReference::parse("child-card").unwrap(),
            supplied_inputs: supplied
                .iter()
                .map(|(name, value)| {
                    (
                        ComponentInputName::parse(name).unwrap(),
                        (*value).to_owned(),
                    )
                })
                .collect(),
            children: Vec::new(),
            source_ordinal: 1,
        };
        let mut result = String::new();
        serialize_unresolved_nodes(&[node], &mut ComponentSemanticEncoder::new(&mut result));
        result
    };
    assert_ne!(
        encode(&[("a", "x:b=y"), ("b", "z")]),
        encode(&[("a", "x"), ("b", "y:b=z")])
    );
    assert_eq!(
        encode(&[("a", "first"), ("b", "second")]),
        encode(&[("b", "second"), ("a", "first")])
    );
}

#[test]
fn resolved_input_compatibility_preserves_literal_family_order_and_value_independence() {
    let value = |name, input_type, value| ResolvedComponentInput {
        declaration: ComponentInputDeclaration::new(
            ComponentInputName::parse(name).unwrap(),
            input_type,
            true,
            None,
            None,
            None,
        ),
        value: Arc::new(value),
        provenance: ComponentInputProvenance::Supplied,
    };
    let first = value(
        "first",
        ComponentInputType::String,
        ComponentInputValue::String("one".to_owned()),
    );
    let second = value(
        "second",
        ComponentInputType::Boolean,
        ComponentInputValue::Boolean(true),
    );
    let original = ResolvedComponentInputs::new(vec![first.clone(), second.clone()]).unwrap();
    let changed_value = ResolvedComponentInputs::new(vec![
        value(
            "first",
            ComponentInputType::String,
            ComponentInputValue::String("different".to_owned()),
        ),
        second.clone(),
    ])
    .unwrap();
    assert!(original.is_structurally_compatible_with(&changed_value));
    assert_ne!(original.version(), changed_value.version());
    assert!(!original.is_structurally_compatible_with(
        &ResolvedComponentInputs::new(vec![second.clone(), first.clone()]).unwrap()
    ));
    assert!(
        !original
            .is_structurally_compatible_with(&ResolvedComponentInputs::new(vec![first]).unwrap())
    );
    assert!(
        !original.is_structurally_compatible_with(
            &ResolvedComponentInputs::new(vec![
                value(
                    "first",
                    ComponentInputType::Number,
                    ComponentInputValue::Number(ComponentNumber::parse("1").unwrap())
                ),
                second
            ])
            .unwrap()
        )
    );
}
