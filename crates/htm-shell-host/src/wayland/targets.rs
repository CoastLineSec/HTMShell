//! Resolve exact surface selectors only on output events. Watched replacements
//! cannot change the set of template IDs or their output scopes.
use super::{OutputCatalog, OutputKey, SessionOptions};
use crate::manifest::OutputScope;
use crate::output::NameMatch;
use std::collections::BTreeSet;

struct Target {
    template_id: String,
    name: String,
    resolution: Option<NameMatch>,
}

pub(super) struct OutputTargets(Vec<Target>);

impl OutputTargets {
    pub(super) fn new(options: &SessionOptions) -> Self {
        let SessionOptions::Manifest(options) = options else {
            return Self(Vec::new());
        };
        Self(
            options
                .manifest
                .manifest()
                .surfaces
                .iter()
                .filter_map(|template| {
                    let OutputScope::Named(name) = template.outputs() else {
                        return None;
                    };
                    Some(Target {
                        template_id: template.id().into(),
                        name,
                        resolution: None,
                    })
                })
                .collect(),
        )
    }

    pub(super) fn has_names(&self) -> bool {
        !self.0.is_empty()
    }

    pub(super) fn includes(&self, template_id: &str, key: OutputKey) -> bool {
        self.0
            .iter()
            .find(|target| target.template_id == template_id)
            .is_none_or(|target| target.resolution == Some(NameMatch::Selected(key)))
    }

    /// A name appearing on B can revoke a selection on A, or vice versa.
    /// Revisit both generations, without retrying unrelated retired outputs.
    pub(super) fn refresh(
        &mut self,
        catalog: &OutputCatalog,
        fractional_available: bool,
        affected: &mut BTreeSet<OutputKey>,
    ) {
        for target in &mut self.0 {
            let next = catalog.resolve_name(&target.name, fractional_available);
            if target.resolution == Some(next) {
                continue;
            }
            if let Some(NameMatch::Selected(previous)) = target.resolution.replace(next) {
                affected.insert(previous);
            }
            let reason = match next {
                NameMatch::Selected(key) => {
                    affected.insert(key);
                    continue;
                }
                NameMatch::Missing => "no ready display reports this exact name",
                NameMatch::Ambiguous => "more than one display reports this name",
                NameMatch::UnsupportedScale(_) => {
                    "this display needs fractional-scale and viewporter support"
                }
            };
            eprintln!(
                "htmshell-live: surface #{} inactive: {reason} for data-htm-output={:?}. Waiting for one eligible match; check the compositor's output names or omit the attribute on all linked surfaces and restart for all displays.",
                target.template_id, target.name
            );
        }
    }
}
