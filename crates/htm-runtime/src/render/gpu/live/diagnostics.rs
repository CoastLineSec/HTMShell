//! Opt-in raw backing evidence for the two retained validation workloads.
//! The independent geometry and byte comparisons run in the parent process.
use super::{
    DamageRenderDecision, GpuPreparedScene, VelloOffscreenRenderer, create_backing_image,
    render_prepared_target, tests::read_as, wgpu,
};
use crate::render::FramePlan;
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
};

pub(super) struct Capture {
    root: PathBuf,
    copies: Vec<Value>,
}

impl Capture {
    pub(super) fn requested() -> Option<Self> {
        Some(Self {
            root: std::env::var_os("HTMSHELL_GPU_DIAGNOSTICS")?.into(),
            copies: Vec::new(),
        })
    }

    pub(super) fn copy(
        &mut self,
        tile: &super::super::partial::DamageTile,
        source: &wgpu::TexelCopyTextureInfo<'_>,
        destination: &wgpu::TexelCopyTextureInfo<'_>,
        extent: wgpu::Extent3d,
    ) {
        // Record the descriptors actually passed to the encoder, not a
        // reconstruction from the planner's intersection algorithm.
        self.copies.push(json!({
            "src": [source.origin.x, source.origin.y],
            "target": [destination.texture.width(), destination.texture.height()],
            "single_layer": source.origin.z == 0 && destination.origin.z == 0
                && source.mip_level == 0 && destination.mip_level == 0
                && extent.depth_or_array_layers == 1,
            "dst": [destination.origin.x, destination.origin.y, extent.width, extent.height],
            "scratch": [tile.scratch_origin_x, tile.scratch_origin_y,
                source.texture.width(), source.texture.height()],
            "core": [tile.core.x, tile.core.y, tile.core.width, tile.core.height],
        }));
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn save(
        &mut self,
        case: &str,
        backend: &mut VelloOffscreenRenderer,
        layout: &wgpu::BindGroupLayout,
        fresh: &wgpu::Texture,
        decision: &DamageRenderDecision,
        initial: (&FramePlan, &GpuPreparedScene),
        updated: (&FramePlan, &GpuPreparedScene),
        pixels: [&[u8]; 3],
    ) {
        let Some((id, sequence)) = backend.trace.last_record() else {
            return;
        };
        let (width, height) = (fresh.width(), fresh.height());
        let directory = self.root.join(case);
        let metadata = json!({
            "case": case, "test": std::thread::current().name(), "process": std::process::id(),
            "id": id, "generation": backend.device_generation.0, "fresh_sequence": sequence,
            "width": width, "height": height, "format": format!("{:?}", fresh.format()),
            "scale": [updated.0.scale_numerator, updated.0.scale_denominator],
            "revisions": [initial.0.scene_revision.0, updated.0.scene_revision.0],
            "damage": decision.physical_damage().iter()
                .map(|r| [r.x,r.y,r.width,r.height]).collect::<Vec<_>>(),
            "copies": std::mem::take(&mut self.copies),
        });

        let write =
            |name: &str, bytes: &[u8]| fs::File::create_new(directory.join(name))?.write_all(bytes);
        let generation = backend.device_generation;
        let trace = backend.trace.clone();
        let failed = |kind, error: &io::Error| {
            trace.diagnostic_failure(generation, kind, &error.to_string());
        };
        let mut capture = || -> io::Result<()> {
            fs::create_dir(&directory)?;
            for (file, bytes) in ["I.rgba", "P.rgba", "F.rgba"].into_iter().zip(pixels) {
                write(file, bytes)?;
            }

            // A second map of the untouched F texture is NOT a second draw.
            write(
                "R.rgba",
                &read_as(backend, fresh, width, height, "diagnostic-R")
                    .inspect_err(|e| failed("diagnostic-R", e))?,
            )?;
            for (file, kind, (plan, prepared)) in [
                ("I2.rgba", "diagnostic-I2", initial),
                ("F2.rgba", "diagnostic-F2", updated),
            ] {
                // Reuse the actual recordings, bypassing the damage decision
                // and tile paths. Never mutate either reference backing.
                let target = create_backing_image(
                    &backend.device,
                    layout,
                    width,
                    height,
                    "HTMShell independent diagnostic redraw",
                );
                render_prepared_target(backend, prepared, plan, 0, 0, &target.view, width, height)
                    .map_err(io::Error::other)
                    .inspect_err(|e| failed(kind, e))?;
                write(
                    file,
                    &read_as(backend, &target.texture, width, height, kind)
                        .inspect_err(|e| failed(kind, e))?,
                )?;
            }
            // Last file is the completion receipt. Partial writes fail closed.
            write("capture.json", &serde_json::to_vec(&metadata)?)
        };
        if let Err(error) = capture() {
            // The runner rejects incomplete artifacts independently from the
            // original functional assertion, which must still run.
            eprintln!("Incomplete retained capture {case}: {error}");
        }
    }
}
