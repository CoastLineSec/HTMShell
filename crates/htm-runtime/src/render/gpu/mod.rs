mod blur_effects;
mod color_effects;
mod live;
mod painter;
mod partial;
mod shadow_effects;

#[cfg(test)]
mod atlas_regression;
#[cfg(test)]
mod filter_bounds_tests;
#[cfg(test)]
mod validation;

pub use live::{
    LiveGpuBackendInfo, LiveGpuConfiguration, LiveGpuError, LiveGpuErrorKind, LiveGpuPresenter,
    LiveGpuStatistics, LiveWaylandHandle, PendingLiveGpuFrame,
};

use super::cpu::CpuPreparedScene;
#[cfg(test)]
use super::cpu::CpuReferenceRenderer;
use super::cpu_effects::{CpuEffectPlan, collect_effect_plans};
use super::{
    BackendError, BackendErrorKind, DamageRegion, FramePlan, PixelFormat, RenderResult,
    RenderSurfaceId, RenderTarget, Renderer, ResourceLifecycle, SceneEffect, SceneNodeKind,
    SceneResourceId, SceneResourceVersion, SceneRevision, logical_damage_to_physical,
};
use crate::ExperimentalDocumentIdentity;
#[cfg(test)]
use anyrender::PaintScene;
use kurbo::Affine;
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::num::NonZeroUsize;
use std::pin::pin;
use std::sync::mpsc;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};
use vello::wgpu;

#[cfg(test)]
pub(crate) const GPU_BACKEND_NAME: &str = "Vello";
#[cfg(test)]
pub(crate) const GPU_BACKEND_VERSION: &str = "0.12.1";
pub(crate) const MAX_GPU_TARGET_BYTES: u64 = crate::frame_geometry::MAX_FRAME_BYTES as u64;
pub(crate) const MAX_GPU_CACHE_ENTRIES: usize = 16_384;
pub(crate) const MAX_GPU_CACHE_BYTES: u64 = 512 * 1024 * 1024;
pub(crate) const MAX_GPU_RESOURCE_BYTES: u64 = 64 * 1024 * 1024;
const GPU_WAIT_TIMEOUT: Duration = Duration::from_secs(5);
const COPY_BYTES_PER_PIXEL: u32 = 4;
const COPY_ROW_ALIGNMENT: u32 = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GpuCoverage {
    Native,
    HybridResource,
    CpuFrameFallback,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg(test)]
pub(crate) enum RenderPath {
    Gpu,
    CpuFallback,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BackendInfo {
    pub name: String,
    pub backend: String,
    pub device_type: String,
    pub driver: String,
    pub max_texture_dimension_2d: u32,
    pub max_buffer_size: u64,
    pub adapter_selection_micros: u128,
    pub device_creation_micros: u128,
    pub pipeline_creation_micros: u128,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct GpuStatistics {
    pub target_creations: u64,
    pub target_resizes: u64,
    pub frames_rendered: u64,
    pub full_target_renders: u64,
    pub readbacks: u64,
    pub resource_admissions: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub cache_evictions: u64,
    pub fallback_requests: u64,
    pub resets: u64,
    pub last_readback_micros: u64,
    pub total_readback_micros: u64,
    pub gpu_color_filter_layer_creations: u64,
    pub gpu_color_filter_layer_reuses: u64,
    pub gpu_color_filter_passes: u64,
    pub gpu_color_filter_identity_suppressions: u64,
    pub gpu_color_filter_partial_frames: u64,
    pub gpu_color_filter_full_frames: u64,
    pub gpu_color_filter_operation_uploads: u64,
    pub gpu_color_filter_cache_hits: u64,
    pub gpu_color_filter_fallback_requests: u64,
    pub gpu_color_filter_allocation_failures: u64,
    pub gpu_color_filter_pipeline_failures: u64,
    pub gpu_color_filter_device_resets: u64,
    pub gpu_color_filter_pixels: u64,
    pub gpu_effect_image_handle_creations: u64,
    pub gpu_effect_image_handle_reuses: u64,
    pub gpu_effect_image_handle_replacements: u64,
    pub gpu_effect_image_last_layer_ordinal: u64,
    pub gpu_effect_image_last_width: u32,
    pub gpu_effect_image_last_height: u32,
    pub gpu_effect_image_last_diagnostic_id: u64,
    pub gpu_blur_layer_creations: u64,
    pub gpu_blur_layer_reuses: u64,
    pub gpu_blur_gaussian_frames: u64,
    pub gpu_blur_three_box_frames: u64,
    pub gpu_blur_gaussian_passes: u64,
    pub gpu_blur_box_passes: u64,
    pub gpu_blur_premultiply_conversions: u64,
    pub gpu_blur_unpremultiply_conversions: u64,
    pub gpu_blur_kernel_uploads: u64,
    pub gpu_blur_kernel_cache_hits: u64,
    pub gpu_blur_box_parameter_uploads: u64,
    pub gpu_blur_partial_frames: u64,
    pub gpu_blur_full_frames: u64,
    pub gpu_spatial_cpu_fallbacks: u64,
    pub gpu_blur_guarded_replay_pixels: u64,
    pub gpu_blur_output_pixels: u64,
    pub gpu_blur_allocation_failures: u64,
    pub gpu_blur_pipeline_failures: u64,
    pub gpu_blur_device_resets: u64,
    pub gpu_shadow_layer_creations: u64,
    pub gpu_shadow_layer_reuses: u64,
    pub gpu_shadow_mask_extractions: u64,
    pub gpu_shadow_mask_allocations: u64,
    pub gpu_shadow_mask_blur_passes: u64,
    pub gpu_shadow_fractional_offset_samples: u64,
    pub gpu_shadow_colorization_passes: u64,
    pub gpu_shadow_composition_passes: u64,
    pub gpu_shadow_identity_suppressions: u64,
    pub gpu_shadow_partial_frames: u64,
    pub gpu_shadow_full_frames: u64,
    pub gpu_shadow_cpu_fallbacks: u64,
    pub gpu_shadow_parameter_uploads: u64,
    pub gpu_shadow_cache_hits: u64,
    pub gpu_shadow_allocation_failures: u64,
    pub gpu_shadow_pipeline_failures: u64,
    pub gpu_shadow_device_resets: u64,
    pub gpu_shadow_guarded_replay_pixels: u64,
    pub gpu_shadow_output_pixels: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct DeviceGeneration(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct TargetGeneration(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PreparedResourceKind {
    Font,
    ShapedText,
    Svg,
    RasterImage,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct CacheKey {
    device: DeviceGeneration,
    id: SceneResourceId,
    version: SceneResourceVersion,
    kind: PreparedResourceKind,
}

#[derive(Debug, Clone)]
struct CacheEntry {
    byte_len: u64,
    last_use: u64,
}

#[derive(Debug, Default)]
struct GpuResourceCache {
    entries: BTreeMap<CacheKey, CacheEntry>,
    bytes: u64,
    use_sequence: u64,
}

impl GpuResourceCache {
    fn prepare(
        &mut self,
        generation: DeviceGeneration,
        plan: &FramePlan,
        statistics: &mut GpuStatistics,
    ) -> Result<(), BackendError> {
        // Build the current ID/version index once. Retiring each cache entry
        // must not rescan the complete retained resource vector.
        let versions: BTreeMap<_, _> = plan
            .scene
            .resources
            .iter()
            .map(|resource| (&resource.id, resource.version))
            .collect();
        self.entries.retain(|key, entry| {
            let replaced = versions
                .get(&key.id)
                .is_some_and(|version| *version != key.version);
            let keep = key.device == generation && !replaced;
            if !keep {
                self.bytes = self.bytes.saturating_sub(entry.byte_len);
            }
            keep
        });

        for resource in &plan.scene.resources {
            if resource.lifecycle != ResourceLifecycle::Ready {
                continue;
            }
            let byte_len = u64::try_from(resource.byte_len.unwrap_or(0)).map_err(|_| {
                BackendError::new(
                    BackendErrorKind::ResourcePreparation,
                    "GPU resource byte length cannot be represented",
                    false,
                )
            })?;
            if byte_len > MAX_GPU_RESOURCE_BYTES {
                return Err(BackendError::new(
                    BackendErrorKind::FallbackRequired,
                    "GPU resource exceeds the bounded single-resource limit",
                    true,
                ));
            }
            self.use_sequence = self.use_sequence.checked_add(1).ok_or_else(|| {
                BackendError::new(
                    BackendErrorKind::BackendReset,
                    "GPU resource-cache use sequence exhausted",
                    true,
                )
            })?;
            let key = CacheKey {
                device: generation,
                id: resource.id.clone(),
                version: resource.version,
                kind: match resource.id.kind {
                    super::ResourceKind::Font => PreparedResourceKind::Font,
                    super::ResourceKind::ShapedText => PreparedResourceKind::ShapedText,
                    super::ResourceKind::Svg => PreparedResourceKind::Svg,
                    super::ResourceKind::RasterImage => PreparedResourceKind::RasterImage,
                },
            };
            if let Some(entry) = self.entries.get_mut(&key) {
                entry.last_use = self.use_sequence;
                statistics.cache_hits = statistics.cache_hits.saturating_add(1);
                continue;
            }
            statistics.cache_misses = statistics.cache_misses.saturating_add(1);
            while self.entries.len() >= MAX_GPU_CACHE_ENTRIES
                || self.bytes.saturating_add(byte_len) > MAX_GPU_CACHE_BYTES
            {
                let Some(oldest) = self
                    .entries
                    .iter()
                    .min_by_key(|(key, entry)| (entry.last_use, *key))
                    .map(|(key, _)| key.clone())
                else {
                    return Err(BackendError::new(
                        BackendErrorKind::FallbackRequired,
                        "GPU resource cache cannot admit the requested resource",
                        true,
                    ));
                };
                if let Some(entry) = self.entries.remove(&oldest) {
                    self.bytes = self.bytes.saturating_sub(entry.byte_len);
                    statistics.cache_evictions = statistics.cache_evictions.saturating_add(1);
                }
            }
            self.bytes = self.bytes.checked_add(byte_len).ok_or_else(|| {
                BackendError::new(
                    BackendErrorKind::ResourcePreparation,
                    "GPU resource-cache size overflow",
                    false,
                )
            })?;
            self.entries.insert(
                key,
                CacheEntry {
                    byte_len,
                    last_use: self.use_sequence,
                },
            );
            statistics.resource_admissions = statistics.resource_admissions.saturating_add(1);
        }
        Ok(())
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
        self.use_sequence = 0;
    }
}

#[derive(Clone)]
pub(crate) struct GpuPreparedScene {
    document: ExperimentalDocumentIdentity,
    revision: SceneRevision,
    recording: anyrender::Scene,
    resources: Vec<(SceneResourceId, SceneResourceVersion)>,
    effect_plans: Vec<CpuEffectPlan>,
}

impl GpuPreparedScene {
    pub(crate) fn from_cpu(
        document: ExperimentalDocumentIdentity,
        prepared: CpuPreparedScene,
        resources: Vec<(SceneResourceId, SceneResourceVersion)>,
        effect_plans: Vec<CpuEffectPlan>,
    ) -> Self {
        Self {
            document,
            revision: prepared.revision,
            recording: prepared.recording,
            resources,
            effect_plans,
        }
    }
}

struct OffscreenTarget {
    #[allow(
        dead_code,
        reason = "records target allocation generation; current painter does not consume this metadata"
    )]
    generation: TargetGeneration,
    descriptor: RenderTarget,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    readback: wgpu::Buffer,
    padded_bytes_per_row: u32,
    initialized: bool,
}

fn retain_live_recordings<T>(
    recordings: &mut BTreeMap<(ExperimentalDocumentIdentity, SceneRevision), T>,
    owners: &BTreeMap<RenderSurfaceId, ExperimentalDocumentIdentity>,
) {
    let live: BTreeSet<_> = owners.values().copied().collect();
    recordings.retain(|(document, _), _| live.contains(document));
}

pub(crate) struct VelloOffscreenRenderer {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: vello::Renderer,
    effect_image_cache: color_effects::EffectImageCache,
    color_effect_pipeline: Option<color_effects::ColorEffectPipeline>,
    blur_effect_pipelines: Option<blur_effects::BlurEffectPipelines>,
    shadow_effect_pipelines: Option<shadow_effects::ShadowEffectPipelines>,
    info: BackendInfo,
    #[cfg(test)]
    trace: validation::Trace,
    device_generation: DeviceGeneration,
    next_target_generation: u64,
    targets: BTreeMap<RenderSurfaceId, OffscreenTarget>,
    prepared: BTreeMap<(ExperimentalDocumentIdentity, SceneRevision), GpuPreparedScene>,
    prepared_surfaces: BTreeMap<RenderSurfaceId, ExperimentalDocumentIdentity>,
    cache: GpuResourceCache,
    statistics: GpuStatistics,
    shutdown: bool,
}

impl VelloOffscreenRenderer {
    #[cfg(test)]
    pub(crate) fn new(force_software_adapter: bool) -> Result<Self, BackendError> {
        validation::initialize(force_software_adapter).0
    }

    fn adapters(
        instance: &wgpu::Instance,
        force_software_adapter: bool,
        compatible_surface: Option<&wgpu::Surface<'_>>,
        #[cfg(test)] mut audit: Option<&mut validation::Attempt>,
    ) -> Result<Vec<wgpu::Adapter>, BackendError> {
        let mut adapters = bounded_block_on(
            instance.enumerate_adapters(wgpu::Backends::VULKAN | wgpu::Backends::GL),
            GPU_WAIT_TIMEOUT,
        )?;
        adapters.retain(|adapter| {
            let info = adapter.get_info();
            let format = adapter.get_texture_format_features(wgpu::TextureFormat::Rgba8Unorm);
            let eligible =
                adapter_eligibility(&info, format.allowed_usages, force_software_adapter, || {
                    compatible_surface.map(|surface| surface.get_capabilities(adapter))
                });
            #[cfg(test)]
            if let Some(audit) = audit.as_mut() {
                return audit.inspect(&info, eligible);
            }
            eligible.is_ok()
        });
        adapters.sort_by_key(|adapter| adapter_rank(&adapter.get_info()));
        Ok(adapters)
    }

    fn new_with_instance(
        instance: wgpu::Instance,
        force_software_adapter: bool,
        compatible_surface: Option<&wgpu::Surface<'_>>,
        #[cfg(test)] mut audit: Option<&mut validation::Attempt>,
    ) -> Result<Self, BackendError> {
        let adapter_selection_started = Instant::now();
        let adapters = Self::adapters(
            &instance,
            force_software_adapter,
            compatible_surface,
            #[cfg(test)]
            audit.as_deref_mut(),
        )?;
        #[cfg(test)]
        if let Some(audit) = audit.as_mut() {
            audit.select(adapters.first().map(wgpu::Adapter::get_info).as_ref())?;
        }
        let adapter = adapters.into_iter().next().ok_or_else(|| {
            BackendError::new(
                BackendErrorKind::AdapterUnavailable,
                "no compatible Vulkan or GLES offscreen adapter",
                true,
            )
        })?;
        let adapter_selection_micros = adapter_selection_started.elapsed().as_micros();
        let limits = adapter.limits();
        if limits.max_texture_dimension_2d == 0
            || limits.max_buffer_size < COPY_ROW_ALIGNMENT.into()
        {
            return Err(BackendError::new(
                BackendErrorKind::UnsupportedCapability,
                "adapter limits cannot support the bounded offscreen target",
                false,
            ));
        }
        let descriptor = wgpu::DeviceDescriptor {
            label: Some("HTMShell offscreen Vello device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default().using_resolution(limits.clone()),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            trace: wgpu::Trace::Off,
        };
        let device_creation_started = Instant::now();
        let (device, queue) =
            bounded_block_on(adapter.request_device(&descriptor), GPU_WAIT_TIMEOUT)?.map_err(
                |error| {
                    BackendError::new(
                        BackendErrorKind::DeviceCreation,
                        format!("offscreen GPU device creation failed: {error}"),
                        true,
                    )
                },
            )?;
        let device_creation_micros = device_creation_started.elapsed().as_micros();
        let pipeline_creation_started = Instant::now();
        let renderer = vello::Renderer::new(
            &device,
            vello::RendererOptions {
                use_cpu: false,
                antialiasing_support: vello::AaSupport::area_only(),
                num_init_threads: NonZeroUsize::new(1),
                pipeline_cache: None,
            },
        )
        .map_err(|error| {
            BackendError::new(
                BackendErrorKind::PipelineCreation,
                format!("Vello pipeline initialization failed: {error}"),
                true,
            )
        })?;
        let statistics = GpuStatistics::default();
        let pipeline_creation_micros = pipeline_creation_started.elapsed().as_micros();
        let adapter_info = adapter.get_info();
        #[cfg(test)]
        if let Some(audit) = audit.as_ref() {
            audit.verify(&adapter_info)?;
        }
        let info = BackendInfo {
            name: adapter_info.name,
            backend: format!("{:?}", adapter_info.backend),
            device_type: format!("{:?}", adapter_info.device_type),
            driver: adapter_info.driver,
            max_texture_dimension_2d: limits.max_texture_dimension_2d,
            max_buffer_size: limits.max_buffer_size,
            adapter_selection_micros,
            device_creation_micros,
            pipeline_creation_micros,
        };
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            renderer,
            effect_image_cache: color_effects::EffectImageCache::default(),
            color_effect_pipeline: None,
            blur_effect_pipelines: None,
            shadow_effect_pipelines: None,
            info,
            #[cfg(test)]
            trace: audit.map(|a| a.trace.clone()).unwrap_or_default(),
            device_generation: DeviceGeneration(1),
            next_target_generation: 0,
            targets: BTreeMap::new(),
            prepared: BTreeMap::new(),
            prepared_surfaces: BTreeMap::new(),
            cache: GpuResourceCache::default(),
            statistics,
            shutdown: false,
        })
    }

    #[cfg(test)]
    pub(crate) fn info(&self) -> &BackendInfo {
        &self.info
    }

    pub(crate) fn statistics(&self) -> GpuStatistics {
        self.statistics
    }

    pub(crate) fn cache_usage(&self) -> (usize, u64) {
        (self.cache.entries.len(), self.cache.bytes)
    }

    fn release_surface_recording(&mut self, surface: RenderSurfaceId) {
        self.prepared_surfaces.remove(&surface);
        retain_live_recordings(&mut self.prepared, &self.prepared_surfaces);
        // Only metadata not referenced by a surviving recording is retired.
        self.release_resources(&[])
            .expect("GPU metadata retirement is infallible");
    }

    fn allocate_target(&mut self, target: RenderTarget) -> Result<OffscreenTarget, BackendError> {
        validate_target(target, &self.info)?;
        let row_bytes = target
            .width
            .checked_mul(COPY_BYTES_PER_PIXEL)
            .ok_or_else(|| {
                BackendError::new(
                    BackendErrorKind::TargetAllocation,
                    "GPU target row-byte calculation overflowed",
                    false,
                )
            })?;
        let padded_bytes_per_row = row_bytes.next_multiple_of(COPY_ROW_ALIGNMENT);
        let readback_bytes = u64::from(padded_bytes_per_row)
            .checked_mul(u64::from(target.height))
            .ok_or_else(|| {
                BackendError::new(
                    BackendErrorKind::TargetAllocation,
                    "GPU readback-buffer size overflowed",
                    false,
                )
            })?;
        if readback_bytes > self.info.max_buffer_size || readback_bytes > MAX_GPU_TARGET_BYTES {
            return Err(BackendError::new(
                BackendErrorKind::TargetAllocation,
                "GPU target exceeds the bounded readback-buffer limit",
                true,
            ));
        }
        self.next_target_generation =
            self.next_target_generation.checked_add(1).ok_or_else(|| {
                BackendError::new(
                    BackendErrorKind::BackendReset,
                    "GPU target generation exhausted",
                    true,
                )
            })?;
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("HTMShell offscreen Vello target"),
            size: wgpu::Extent3d {
                width: target.width,
                height: target.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("HTMShell offscreen Vello readback"),
            size: readback_bytes,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Ok(OffscreenTarget {
            generation: TargetGeneration(self.next_target_generation),
            descriptor: target,
            texture,
            view,
            readback,
            padded_bytes_per_row,
            initialized: false,
        })
    }

    fn coverage(plan: &FramePlan) -> Result<GpuCoverage, BackendError> {
        let mut coverage = GpuCoverage::Native;
        for node in &plan.scene.nodes {
            coverage = merge_coverage(coverage, node_coverage(node.kind));
            for effect in &node.effects {
                coverage = merge_coverage(coverage, effect_coverage(effect));
            }
        }
        if coverage == GpuCoverage::Unsupported {
            return Err(BackendError::new(
                BackendErrorKind::UnsupportedCapability,
                "retained scene contains unsupported GPU content",
                false,
            ));
        }
        Ok(coverage)
    }

    #[cfg(test)]
    fn read_proof(&self, target: &OffscreenTarget) -> Result<Vec<u8>, BackendError> {
        let pixels = Self::read_target(&self.device, target)?;
        self.trace.mapped(self.device_generation, "texture");
        Ok(pixels)
    }

    fn read_target(
        device: &wgpu::Device,
        target: &OffscreenTarget,
    ) -> Result<Vec<u8>, BackendError> {
        let slice = target.readback.slice(..);
        let (sender, receiver) = mpsc::sync_channel(1);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(GPU_WAIT_TIMEOUT),
            })
            .map_err(|error| {
                BackendError::new(
                    BackendErrorKind::Timeout,
                    format!("GPU readback polling failed: {error}"),
                    true,
                )
            })?;
        receiver
            .recv_timeout(Duration::from_millis(1))
            .map_err(|_| {
                BackendError::new(
                    BackendErrorKind::Timeout,
                    "GPU readback callback did not complete",
                    true,
                )
            })?
            .map_err(|error| {
                BackendError::new(
                    BackendErrorKind::Readback,
                    format!("GPU readback mapping failed: {error}"),
                    true,
                )
            })?;
        let mapped = slice.get_mapped_range().map_err(|error| {
            BackendError::new(
                BackendErrorKind::Readback,
                format!("GPU readback range failed: {error}"),
                true,
            )
        })?;
        let row_bytes = usize::try_from(target.descriptor.width)
            .ok()
            .and_then(|width| width.checked_mul(COPY_BYTES_PER_PIXEL as usize))
            .ok_or_else(|| {
                BackendError::new(
                    BackendErrorKind::Readback,
                    "GPU readback row size cannot be represented",
                    false,
                )
            })?;
        let output_len = row_bytes
            .checked_mul(target.descriptor.height as usize)
            .ok_or_else(|| {
                BackendError::new(
                    BackendErrorKind::Readback,
                    "GPU readback output size overflowed",
                    false,
                )
            })?;
        let mut pixels = vec![0; output_len];
        for row in 0..target.descriptor.height as usize {
            let source_start = row * target.padded_bytes_per_row as usize;
            let destination_start = row * row_bytes;
            pixels[destination_start..destination_start + row_bytes]
                .copy_from_slice(&mapped[source_start..source_start + row_bytes]);
        }
        drop(mapped);
        target.readback.unmap();
        // Vello's Rgba8Unorm storage target contains straight-alpha color.
        // HTMShell's renderer contract and wl_shm reference path use
        // premultiplied RGBA bytes, so conversion happens once at readback.
        premultiply_rgba8_in_place(&mut pixels);
        Ok(pixels)
    }
}

impl Renderer for VelloOffscreenRenderer {
    type Prepared = GpuPreparedScene;

    fn create_target(
        &mut self,
        surface: RenderSurfaceId,
        target: RenderTarget,
    ) -> Result<(), BackendError> {
        if self.shutdown {
            return Err(BackendError::new(
                BackendErrorKind::BackendUnavailable,
                "GPU backend is shut down",
                false,
            ));
        }
        let allocated = self.allocate_target(target)?;
        if let Some(replaced) = self.targets.insert(surface, allocated) {
            replaced.texture.destroy();
            replaced.readback.destroy();
        }
        self.statistics.target_creations = self.statistics.target_creations.saturating_add(1);
        Ok(())
    }

    fn resize_target(
        &mut self,
        surface: RenderSurfaceId,
        target: RenderTarget,
    ) -> Result<(), BackendError> {
        if !self.targets.contains_key(&surface) {
            return Err(BackendError::new(
                BackendErrorKind::StaleGeneration,
                "cannot resize a missing GPU target",
                true,
            ));
        }
        self.create_target(surface, target)?;
        self.statistics.target_resizes = self.statistics.target_resizes.saturating_add(1);
        Ok(())
    }

    fn prepare(&mut self, plan: &FramePlan, prepared: Self::Prepared) -> Result<(), BackendError> {
        validate_plan(plan)?;
        if prepared.document != plan.document || prepared.revision != plan.scene_revision {
            return Err(BackendError::new(
                BackendErrorKind::StaleGeneration,
                "GPU prepared recording does not match the frame plan generation",
                true,
            ));
        }
        let coverage = Self::coverage(plan)?;
        if coverage == GpuCoverage::CpuFrameFallback {
            self.statistics.fallback_requests = self.statistics.fallback_requests.saturating_add(1);
            self.statistics.gpu_color_filter_fallback_requests = self
                .statistics
                .gpu_color_filter_fallback_requests
                .saturating_add(1);
            return Err(BackendError::new(
                BackendErrorKind::FallbackRequired,
                "retained scene contains an effect assigned to CPU frame fallback",
                true,
            ));
        }
        self.cache
            .prepare(self.device_generation, plan, &mut self.statistics)?;
        self.prepared_surfaces
            .insert(plan.surface, prepared.document);
        retain_live_recordings(&mut self.prepared, &self.prepared_surfaces);
        self.prepared
            .retain(|(document, _), _| *document != prepared.document);
        self.prepared
            .insert((prepared.document, prepared.revision), prepared);
        Ok(())
    }

    fn render(
        &mut self,
        plan: &FramePlan,
        target: RenderTarget,
    ) -> Result<RenderResult, BackendError> {
        self.effect_image_cache.frame_bindings.clear();
        validate_plan(plan)?;
        let physical_damage = logical_damage_to_physical(
            &plan.damage,
            plan.logical_width,
            plan.logical_height,
            plan.physical_width,
            plan.physical_height,
            plan.scale_numerator,
            plan.scale_denominator,
        );
        if !matches!(plan.damage, DamageRegion::Empty) && physical_damage.is_empty() {
            return Err(BackendError::new(
                BackendErrorKind::InvalidPlan,
                "GPU frame plan contains incomplete physical damage",
                false,
            ));
        }
        let prepared = self
            .prepared
            .get(&(plan.document, plan.scene_revision))
            .ok_or_else(|| {
                BackendError::new(
                    BackendErrorKind::ResourcePreparation,
                    "GPU recording is unavailable for the requested document revision",
                    true,
                )
            })?
            .clone();
        {
            let offscreen = self.targets.get(&plan.surface).ok_or_else(|| {
                BackendError::new(
                    BackendErrorKind::StaleGeneration,
                    "GPU frame plan targets a missing surface generation",
                    true,
                )
            })?;
            if offscreen.descriptor != target
                || target.width != plan.physical_width
                || target.height != plan.physical_height
                || target.pixel_format != plan.pixel_format
            {
                return Err(BackendError::new(
                    BackendErrorKind::InvalidPlan,
                    "GPU target does not match the immutable frame plan",
                    false,
                ));
            }
        }
        if matches!(plan.damage, DamageRegion::Empty) {
            let offscreen = self
                .targets
                .get(&plan.surface)
                .expect("validated offscreen target remains present");
            if !offscreen.initialized {
                return Err(BackendError::new(
                    BackendErrorKind::InvalidPlan,
                    "empty damage cannot initialize a GPU target",
                    false,
                ));
            }
        } else {
            let scale = f64::from(plan.scale_numerator) / f64::from(plan.scale_denominator);
            let target_view = self
                .targets
                .get(&plan.surface)
                .expect("validated offscreen target remains present")
                .view
                .clone();
            let color_passes_before = self.statistics.gpu_color_filter_passes;
            let gaussian_passes_before = self.statistics.gpu_blur_gaussian_passes;
            let box_passes_before = self.statistics.gpu_blur_box_passes;
            let shadow_passes_before = self.statistics.gpu_shadow_composition_passes;
            color_effects::render_prepared_scene(
                &self.device,
                &self.queue,
                &mut self.renderer,
                &mut self.effect_image_cache,
                &mut self.color_effect_pipeline,
                &mut self.blur_effect_pipelines,
                &mut self.shadow_effect_pipelines,
                &prepared,
                Affine::scale(scale),
                scale,
                &target_view,
                target.width,
                target.height,
                &mut self.statistics,
            )?;
            if self.statistics.gpu_color_filter_passes > color_passes_before {
                self.statistics.gpu_color_filter_full_frames = self
                    .statistics
                    .gpu_color_filter_full_frames
                    .saturating_add(1);
            }
            if self.statistics.gpu_blur_gaussian_passes > gaussian_passes_before {
                self.statistics.gpu_blur_gaussian_frames =
                    self.statistics.gpu_blur_gaussian_frames.saturating_add(1);
            }
            if self.statistics.gpu_blur_box_passes > box_passes_before {
                self.statistics.gpu_blur_three_box_frames =
                    self.statistics.gpu_blur_three_box_frames.saturating_add(1);
            }
            if self.statistics.gpu_blur_gaussian_passes > gaussian_passes_before
                || self.statistics.gpu_blur_box_passes > box_passes_before
            {
                self.statistics.gpu_blur_full_frames =
                    self.statistics.gpu_blur_full_frames.saturating_add(1);
            }
            if self.statistics.gpu_shadow_composition_passes > shadow_passes_before {
                self.statistics.gpu_shadow_full_frames =
                    self.statistics.gpu_shadow_full_frames.saturating_add(1);
            }
            let offscreen = self
                .targets
                .get_mut(&plan.surface)
                .expect("validated offscreen target remains present");
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("HTMShell Vello offscreen readback encoder"),
                });
            encoder.copy_texture_to_buffer(
                offscreen.texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &offscreen.readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(offscreen.padded_bytes_per_row),
                        rows_per_image: None,
                    },
                },
                wgpu::Extent3d {
                    width: target.width,
                    height: target.height,
                    depth_or_array_layers: 1,
                },
            );
            self.queue.submit([encoder.finish()]);
            offscreen.initialized = true;
            self.statistics.frames_rendered = self.statistics.frames_rendered.saturating_add(1);
            self.statistics.full_target_renders =
                self.statistics.full_target_renders.saturating_add(1);
        }
        let readback_started = Instant::now();
        let offscreen = self
            .targets
            .get(&plan.surface)
            .expect("validated offscreen target remains present");
        let pixels = Self::read_target(&self.device, offscreen)?;
        #[cfg(test)]
        self.trace.mapped(
            self.device_generation,
            if matches!(plan.damage, DamageRegion::Empty) {
                "retained"
            } else if Self::coverage(plan)? == GpuCoverage::HybridResource {
                "hybrid-resource"
            } else {
                "frame"
            },
        );
        let readback_micros =
            u64::try_from(readback_started.elapsed().as_micros()).unwrap_or(u64::MAX);
        self.statistics.last_readback_micros = readback_micros;
        self.statistics.total_readback_micros = self
            .statistics
            .total_readback_micros
            .saturating_add(readback_micros);
        self.statistics.readbacks = self.statistics.readbacks.saturating_add(1);
        Ok(RenderResult {
            scene_revision: plan.scene_revision,
            pixels,
            applied_damage: plan.damage.clone(),
            full_raster: true,
            prepared_resources: plan.scene.live_resources(),
        })
    }

    fn readback(&mut self, result: RenderResult) -> Result<Vec<u8>, BackendError> {
        Ok(result.pixels)
    }

    fn release_resources(
        &mut self,
        live: &[(SceneResourceId, SceneResourceVersion)],
    ) -> Result<(), BackendError> {
        let requested_live: BTreeSet<_> = live.iter().cloned().collect();
        let prepared_live: BTreeSet<_> = self
            .prepared
            .values()
            .flat_map(|prepared| prepared.resources.iter().cloned())
            .collect();
        self.cache.entries.retain(|key, entry| {
            let identity = (key.id.clone(), key.version);
            let keep = requested_live.contains(&identity) || prepared_live.contains(&identity);
            if !keep {
                self.cache.bytes = self.cache.bytes.saturating_sub(entry.byte_len);
            }
            keep
        });
        Ok(())
    }

    fn reset(&mut self) -> Result<(), BackendError> {
        for (_, target) in std::mem::take(&mut self.targets) {
            target.texture.destroy();
            target.readback.destroy();
        }
        self.prepared.clear();
        self.prepared_surfaces.clear();
        self.cache.clear();
        self.renderer = vello::Renderer::new(
            &self.device,
            vello::RendererOptions {
                use_cpu: false,
                antialiasing_support: vello::AaSupport::area_only(),
                num_init_threads: NonZeroUsize::new(1),
                pipeline_cache: None,
            },
        )
        .map_err(|error| {
            BackendError::new(
                BackendErrorKind::BackendReset,
                format!("Vello renderer reset failed: {error}"),
                true,
            )
        })?;
        self.effect_image_cache = color_effects::EffectImageCache::default();
        self.color_effect_pipeline = None;
        self.blur_effect_pipelines = None;
        self.shadow_effect_pipelines = None;
        self.device_generation.0 = self.device_generation.0.checked_add(1).ok_or_else(|| {
            BackendError::new(
                BackendErrorKind::BackendReset,
                "GPU device generation exhausted",
                false,
            )
        })?;
        self.statistics.gpu_color_filter_device_resets = self
            .statistics
            .gpu_color_filter_device_resets
            .saturating_add(1);
        self.statistics.gpu_blur_device_resets =
            self.statistics.gpu_blur_device_resets.saturating_add(1);
        self.statistics.gpu_shadow_device_resets =
            self.statistics.gpu_shadow_device_resets.saturating_add(1);
        self.statistics.resets = self.statistics.resets.saturating_add(1);
        Ok(())
    }

    fn release_target(&mut self, surface: RenderSurfaceId) {
        self.release_surface_recording(surface);
        if let Some(target) = self.targets.remove(&surface) {
            target.texture.destroy();
            target.readback.destroy();
        }
    }

    fn shutdown(&mut self) {
        for (_, target) in std::mem::take(&mut self.targets) {
            target.texture.destroy();
            target.readback.destroy();
        }
        self.prepared.clear();
        self.prepared_surfaces.clear();
        self.cache.clear();
        self.device.destroy();
        self.shutdown = true;
    }
}

impl Drop for VelloOffscreenRenderer {
    fn drop(&mut self) {
        if !self.shutdown {
            self.shutdown();
        }
    }
}

#[cfg(test)]
pub(crate) struct OffscreenRenderer<G = VelloOffscreenRenderer> {
    gpu: Option<G>,
    trace: validation::Trace,
    generation: u64,
    cpu: CpuReferenceRenderer,
    target: Option<(RenderSurfaceId, RenderTarget)>,
    last_gpu_error: Option<BackendErrorKind>,
}

#[cfg(test)]
impl OffscreenRenderer {
    pub(crate) fn new(force_software_adapter: bool) -> Self {
        let (gpu, trace) = validation::initialize(force_software_adapter);
        Self {
            last_gpu_error: gpu.as_ref().err().map(|e| e.kind),
            generation: u64::from(gpu.is_ok()),
            gpu: gpu.ok(),
            trace,
            cpu: CpuReferenceRenderer::default(),
            target: None,
        }
    }

    #[cfg(test)]
    fn modeled_unavailable(error: BackendErrorKind) -> Self {
        Self {
            gpu: None,
            cpu: CpuReferenceRenderer::default(),
            target: None,
            last_gpu_error: Some(error),
            trace: validation::Trace::reference(true),
            generation: 0,
        }
    }

    pub(crate) fn backend_info(&self) -> Option<&BackendInfo> {
        self.gpu.as_ref().map(VelloOffscreenRenderer::info)
    }
}
#[cfg(test)]
impl<G: Renderer<Prepared = GpuPreparedScene>> OffscreenRenderer<G> {
    pub(crate) fn last_gpu_error(&self) -> Option<BackendErrorKind> {
        self.last_gpu_error
    }

    pub(crate) fn render(
        &mut self,
        plan: &FramePlan,
        target: RenderTarget,
        prepared: CpuPreparedScene,
    ) -> Result<(Vec<u8>, RenderPath), BackendError> {
        self.ensure_target(plan.surface, target)?;
        self.cpu.prepare(plan, prepared.clone())?;
        if let Some(gpu) = &mut self.gpu {
            let effect_plans = collect_effect_plans(&plan.scene);
            let gpu_prepared = GpuPreparedScene::from_cpu(
                plan.document,
                prepared,
                plan.scene.live_resources(),
                effect_plans,
            );
            let rendered = gpu
                .prepare(plan, gpu_prepared)
                .and_then(|()| gpu.render(plan, target))
                .and_then(|result| gpu.readback(result));
            match rendered {
                Ok(pixels) => return Ok((pixels, RenderPath::Gpu)),
                Err(error) => {
                    self.last_gpu_error = Some(error.kind);
                    if !error.recoverable {
                        return Err(error);
                    }
                }
            }
        }
        let result = self.cpu.render(plan, target)?;
        let pixels = self.cpu.readback(result)?;
        self.trace.cpu(self.generation, self.last_gpu_error);
        Ok((pixels, RenderPath::CpuFallback))
    }

    fn ensure_target(
        &mut self,
        surface: RenderSurfaceId,
        target: RenderTarget,
    ) -> Result<(), BackendError> {
        match self.target {
            None => {
                self.cpu.create_target(surface, target)?;
                if let Some(gpu) = &mut self.gpu
                    && let Err(error) = gpu.create_target(surface, target)
                {
                    self.last_gpu_error = Some(error.kind);
                    self.gpu = None;
                }
            }
            Some((old_surface, _old_target)) if old_surface != surface => {
                self.cpu.release_target(old_surface);
                self.cpu.create_target(surface, target)?;
                if let Some(gpu) = &mut self.gpu {
                    gpu.release_target(old_surface);
                    if let Err(error) = gpu.create_target(surface, target) {
                        self.last_gpu_error = Some(error.kind);
                        self.gpu = None;
                    }
                }
            }
            Some((_, old_target)) if old_target != target => {
                self.cpu.resize_target(surface, target)?;
                if let Some(gpu) = &mut self.gpu
                    && let Err(error) = gpu.resize_target(surface, target)
                {
                    self.last_gpu_error = Some(error.kind);
                    self.gpu = None;
                }
            }
            Some(_) => {}
        }
        self.target = Some((surface, target));
        Ok(())
    }
}

#[cfg(test)]
pub(crate) fn render_prepared_for_test(
    prepared: &super::PreparedRender,
    force_software_adapter: bool,
) -> Result<(Vec<u8>, bool, Option<BackendInfo>), BackendError> {
    let mut renderer = OffscreenRenderer::new(force_software_adapter);
    let target = RenderTarget {
        width: prepared.plan.physical_width,
        height: prepared.plan.physical_height,
        pixel_format: PixelFormat::PremultipliedRgba8,
    };
    let (pixels, path) = renderer.render(&prepared.plan, target, prepared.prepared.clone())?;
    let info = if path == RenderPath::Gpu {
        renderer.backend_info().cloned()
    } else {
        None
    };
    Ok((pixels, path == RenderPath::Gpu, info))
}

fn merge_coverage(left: GpuCoverage, right: GpuCoverage) -> GpuCoverage {
    use GpuCoverage::{CpuFrameFallback, HybridResource, Native, Unsupported};
    match (left, right) {
        (Unsupported, _) | (_, Unsupported) => Unsupported,
        (CpuFrameFallback, _) | (_, CpuFrameFallback) => CpuFrameFallback,
        (HybridResource, _) | (_, HybridResource) => HybridResource,
        (Native, Native) => Native,
    }
}

fn adapter_eligibility(
    info: &wgpu::AdapterInfo,
    usages: wgpu::TextureUsages,
    software_only: bool,
    surface: impl FnOnce() -> Option<wgpu::SurfaceCapabilities>,
) -> Result<(), &'static str> {
    let required = wgpu::TextureUsages::STORAGE_BINDING
        | wgpu::TextureUsages::TEXTURE_BINDING
        | wgpu::TextureUsages::RENDER_ATTACHMENT
        | wgpu::TextureUsages::COPY_SRC;
    if !usages.contains(required) {
        return Err("RGBA8 storage, sampling, rendering and copy-source usage required");
    }
    if software_only && info.device_type != wgpu::DeviceType::Cpu {
        return Err("software adapter required");
    }
    if let Some(caps) = surface() {
        if !caps.formats.iter().any(|format| {
            matches!(
                format,
                wgpu::TextureFormat::Rgba8Unorm
                    | wgpu::TextureFormat::Bgra8Unorm
                    | wgpu::TextureFormat::Rgba8UnormSrgb
                    | wgpu::TextureFormat::Bgra8UnormSrgb
            )
        }) {
            return Err("no compatible RGBA/BGRA surface format");
        }
        if !caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
            return Err("FIFO presentation unavailable");
        }
        if !caps.alpha_modes.iter().any(|mode| {
            matches!(
                mode,
                wgpu::CompositeAlphaMode::PreMultiplied
                    | wgpu::CompositeAlphaMode::PostMultiplied
                    | wgpu::CompositeAlphaMode::Inherit
            )
        }) {
            return Err("surface lacks compatible alpha composition");
        }
    }
    Ok(())
}

fn adapter_rank(info: &wgpu::AdapterInfo) -> (u8, u8, String, u32, u32) {
    let device = match info.device_type {
        wgpu::DeviceType::IntegratedGpu => 0,
        wgpu::DeviceType::DiscreteGpu => 1,
        wgpu::DeviceType::VirtualGpu => 2,
        wgpu::DeviceType::Cpu => 3,
        wgpu::DeviceType::Other => 4,
    };
    let backend = match info.backend {
        wgpu::Backend::Vulkan => 0,
        wgpu::Backend::Gl => 1,
        wgpu::Backend::Metal | wgpu::Backend::Dx12 => 2,
        wgpu::Backend::BrowserWebGpu => 3,
        wgpu::Backend::Noop => 4,
    };
    (
        device,
        backend,
        info.name.to_ascii_lowercase(),
        info.vendor,
        info.device,
    )
}

fn node_coverage(kind: SceneNodeKind) -> GpuCoverage {
    match kind {
        SceneNodeKind::SurfaceClear
        | SceneNodeKind::Box
        | SceneNodeKind::TextRun
        | SceneNodeKind::Svg
        | SceneNodeKind::UnavailableImage => GpuCoverage::Native,
        SceneNodeKind::RasterImage => GpuCoverage::HybridResource,
    }
}

fn effect_coverage(effect: &SceneEffect) -> GpuCoverage {
    match effect {
        SceneEffect::Opacity { .. }
        | SceneEffect::Clip { .. }
        | SceneEffect::Transform { .. }
        | SceneEffect::BackgroundLayers { .. }
        | SceneEffect::BoxShadows { .. } => GpuCoverage::Native,
        SceneEffect::RejectedForegroundFilter { .. } => GpuCoverage::Native,
        SceneEffect::ForegroundFilter { .. } => GpuCoverage::Native,
        SceneEffect::BackdropFilter { .. } => GpuCoverage::CpuFrameFallback,
    }
}

fn validate_target(target: RenderTarget, info: &BackendInfo) -> Result<(), BackendError> {
    crate::frame_geometry::PhysicalFrameSize::new(target.width, target.height).map_err(
        |error| BackendError::new(BackendErrorKind::TargetAllocation, error.to_string(), false),
    )?;
    if target.pixel_format != PixelFormat::PremultipliedRgba8 {
        return Err(BackendError::new(
            BackendErrorKind::UnsupportedCapability,
            "GPU target format is not the canonical premultiplied RGBA8 format",
            false,
        ));
    }
    if target.width > info.max_texture_dimension_2d || target.height > info.max_texture_dimension_2d
    {
        return Err(BackendError::new(
            BackendErrorKind::TargetAllocation,
            "GPU target exceeds the adapter texture-dimension limit",
            true,
        ));
    }
    Ok(())
}

fn validate_plan(plan: &FramePlan) -> Result<(), BackendError> {
    if !plan.presentation_eligible
        || plan.scale_numerator == 0
        || plan.scale_denominator == 0
        || plan.physical_width == 0
        || plan.physical_height == 0
        || plan.scene.document != plan.document
        || plan.scene.revision != plan.scene_revision
    {
        return Err(BackendError::new(
            BackendErrorKind::InvalidPlan,
            "GPU frame plan failed generation, scale, size, or eligibility validation",
            false,
        ));
    }
    Ok(())
}

fn premultiply_rgba8_in_place(pixels: &mut [u8]) {
    for pixel in pixels
        .as_chunks_mut::<{ COPY_BYTES_PER_PIXEL as usize }>()
        .0
    {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
}

fn bounded_block_on<F: Future>(future: F, timeout: Duration) -> Result<F::Output, BackendError> {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    let deadline = Instant::now() + timeout;
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(output) => return Ok(output),
            Poll::Pending if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(2));
            }
            Poll::Pending => {
                return Err(BackendError::new(
                    BackendErrorKind::Timeout,
                    "bounded GPU initialization wait timed out",
                    true,
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{LogicalRect, ViewportSpec};
    use crate::render::{
        BlurEffect, CanonicalF32, ColorEffect, ColorEffectKind, CpuRenderSession, DropShadowEffect,
        EffectColor, ForegroundEffect, ForegroundEffectCoverage, ForegroundEffectId,
        ForegroundEffectLayerMetadata, ForegroundEffectList, FrameReason, FrameReasonSet,
        ResourceKind, ResourceOwner, RetainedScene, SceneBounds, SceneDelta, SceneNode,
        SceneNodeId, SceneResource, SceneResourceKey, SceneSubpart,
    };
    use crate::{
        ExperimentalDocumentIdentity, ExperimentalNodeIdentity, LiveDocument, LiveDocumentKind,
        PackageSnapshotLoader, StateBindingKey,
    };
    use anyrender::render_to_buffer;
    use anyrender_vello_cpu::VelloCpuImageRenderer;
    use blitz_dom::{DocumentConfig, StyleThreading};
    use blitz_html::{HtmlDocument, HtmlProvider};
    use blitz_traits::shell::{ColorScheme, Viewport};
    use std::path::Path;
    use std::sync::Arc;
    use vello::peniko::{
        BlendMode, Blob, Color, Fill, ImageAlphaType, ImageBrush, ImageData, ImageFormat,
        ImageQuality,
    };

    #[test]
    fn initialization_checks_readiness_before_enforcing_the_deadline() {
        assert_eq!(
            bounded_block_on(std::future::ready(42), Duration::ZERO).unwrap(),
            42
        );
        let error = bounded_block_on(std::future::pending::<()>(), Duration::ZERO).unwrap_err();
        assert_eq!(error.kind, BackendErrorKind::Timeout);
        assert!(error.recoverable);
    }

    #[test]
    fn final_surface_release_retires_recordings_without_evicting_survivors() {
        let survivor = ExperimentalDocumentIdentity { serial: 1 };
        let first_surface = RenderSurfaceId {
            instance: 1,
            generation: 1,
        };
        let second_surface = RenderSurfaceId {
            instance: 2,
            generation: 1,
        };
        let retained = Arc::new(vec![1u8]);
        let retained_weak = Arc::downgrade(&retained);
        let mut owners = BTreeMap::from([(first_surface, survivor)]);
        let mut recordings = BTreeMap::from([((survivor, SceneRevision(1)), retained)]);
        for serial in 2..502 {
            let transient = ExperimentalDocumentIdentity { serial };
            let bytes = Arc::new(vec![2u8]);
            let weak = Arc::downgrade(&bytes);
            owners.insert(second_surface, transient);
            recordings.insert((transient, SceneRevision(1)), bytes);
            retain_live_recordings(&mut recordings, &owners);
            assert_eq!(recordings.len(), 2);
            owners.remove(&second_surface);
            retain_live_recordings(&mut recordings, &owners);
            assert_eq!(recordings.len(), 1);
            assert!(weak.upgrade().is_none());
            assert!(retained_weak.upgrade().is_some());
        }
        // Two surfaces may share a document; only its last owner retires it.
        owners.insert(second_surface, survivor);
        owners.remove(&first_surface);
        retain_live_recordings(&mut recordings, &owners);
        assert!(retained_weak.upgrade().is_some());
        owners.clear();
        retain_live_recordings(&mut recordings, &owners);
        assert!(retained_weak.upgrade().is_none());
    }

    fn proof_plan(surface: RenderSurfaceId, effect: Option<SceneEffect>) -> FramePlan {
        let document = ExperimentalDocumentIdentity { serial: 41 };
        let root = SceneNodeId {
            document,
            dom: None,
            subpart: SceneSubpart::Root,
            ordinal: 0,
        };
        let box_id = SceneNodeId {
            document,
            dom: Some(ExperimentalNodeIdentity {
                slot: blitz_dom::NodeId::from_u64(2),
                generation: 7,
            }),
            subpart: SceneSubpart::Box,
            ordinal: 0,
        };
        let bounds = SceneBounds {
            layout: LogicalRect {
                x: 0.0,
                y: 0.0,
                width: 64.0,
                height: 48.0,
            },
            visual: LogicalRect {
                x: 0.0,
                y: 0.0,
                width: 64.0,
                height: 48.0,
            },
            clip: LogicalRect {
                x: 0.0,
                y: 0.0,
                width: 64.0,
                height: 48.0,
            },
            damage: LogicalRect {
                x: 0.0,
                y: 0.0,
                width: 64.0,
                height: 48.0,
            },
        };
        let revision = SceneRevision(1);
        let scene = RetainedScene {
            document,
            revision,
            viewport: ViewportSpec {
                logical_width: 64,
                logical_height: 48,
                ..ViewportSpec::default()
            },
            root,
            nodes: vec![
                SceneNode {
                    id: root,
                    parent: None,
                    children: vec![box_id],
                    kind: SceneNodeKind::SurfaceClear,
                    tree_order: 0,
                    paint_order: 0,
                    visible: true,
                    bounds: bounds.clone(),
                    effects: vec![],
                    resource: None,
                    paint_signature: 1,
                },
                SceneNode {
                    id: box_id,
                    parent: Some(root),
                    children: vec![],
                    kind: SceneNodeKind::Box,
                    tree_order: 1,
                    paint_order: 1,
                    visible: true,
                    bounds,
                    effects: effect.into_iter().collect(),
                    resource: None,
                    paint_signature: 2,
                },
            ],
            resources: vec![],
            content_fingerprint: 3,
        };
        FramePlan {
            surface,
            document,
            scene_revision: revision,
            prior_scene_revision: None,
            logical_width: 64,
            logical_height: 48,
            physical_width: 64,
            physical_height: 48,
            scale_numerator: 120,
            scale_denominator: 120,
            pixel_format: PixelFormat::PremultipliedRgba8,
            clear: true,
            scene: Arc::new(scene),
            delta: SceneDelta {
                from_revision: None,
                to_revision: revision,
                changes: vec![],
                resource_changes: vec![],
                full_scene_replacement: true,
                unchanged_nodes: 0,
            },
            damage: DamageRegion::Full,
            reasons: FrameReasonSet::from([FrameReason::InitialPresentation]),
            full_repaint: true,
            presentation_eligible: true,
        }
    }

    fn modeled_foreground_filter(value: f32) -> SceneEffect {
        let bounds = LogicalRect {
            x: 0.0,
            y: 0.0,
            width: 64.0,
            height: 48.0,
        };
        let list = ForegroundEffectList::from_functions(
            ForegroundEffectId::for_node(
                ExperimentalDocumentIdentity { serial: 41 },
                ExperimentalNodeIdentity {
                    slot: blitz_dom::NodeId::from_u64(2),
                    generation: 7,
                },
            ),
            vec![ForegroundEffect::Color(ColorEffect {
                kind: ColorEffectKind::Brightness,
                value: CanonicalF32::new(value).unwrap(),
            })],
        )
        .unwrap();
        let future_layer = ForegroundEffectLayerMetadata::for_list(&list);
        let coverage = ForegroundEffectCoverage::for_list(&list);
        SceneEffect::ForegroundFilter {
            list,
            source_graphic_bounds: bounds.clone(),
            filtered_bounds: bounds,
            nesting_depth: 1,
            coverage,
            future_layer,
        }
    }

    fn modeled_blur_filter(sigma: f32) -> SceneEffect {
        let source_bounds = LogicalRect {
            x: 0.0,
            y: 0.0,
            width: 64.0,
            height: 48.0,
        };
        let list = ForegroundEffectList::from_functions(
            ForegroundEffectId::for_node(
                ExperimentalDocumentIdentity { serial: 42 },
                ExperimentalNodeIdentity {
                    slot: blitz_dom::NodeId::from_u64(3),
                    generation: 8,
                },
            ),
            vec![ForegroundEffect::Blur(BlurEffect {
                sigma: CanonicalF32::new(sigma).unwrap(),
            })],
        )
        .unwrap();
        let filtered_bounds = list.propagated_bounds(&source_bounds).unwrap();
        let future_layer = ForegroundEffectLayerMetadata::for_list(&list);
        let coverage = ForegroundEffectCoverage::for_list(&list);
        SceneEffect::ForegroundFilter {
            list,
            source_graphic_bounds: source_bounds,
            filtered_bounds,
            nesting_depth: 1,
            coverage,
            future_layer,
        }
    }

    fn modeled_drop_shadow_filter() -> SceneEffect {
        let source_bounds = LogicalRect {
            x: 0.0,
            y: 0.0,
            width: 64.0,
            height: 48.0,
        };
        let list = ForegroundEffectList::from_functions(
            ForegroundEffectId::for_node(
                ExperimentalDocumentIdentity { serial: 43 },
                ExperimentalNodeIdentity {
                    slot: blitz_dom::NodeId::from_u64(4),
                    generation: 9,
                },
            ),
            vec![ForegroundEffect::DropShadow(DropShadowEffect {
                offset_x: CanonicalF32::new(2.0).unwrap(),
                offset_y: CanonicalF32::new(2.0).unwrap(),
                sigma: CanonicalF32::new(1.0).unwrap(),
                color: EffectColor {
                    red: CanonicalF32::new(0.0).unwrap(),
                    green: CanonicalF32::new(0.0).unwrap(),
                    blue: CanonicalF32::new(0.0).unwrap(),
                    alpha: CanonicalF32::new(1.0).unwrap(),
                },
            })],
        )
        .unwrap();
        let filtered_bounds = list.propagated_bounds(&source_bounds).unwrap();
        let future_layer = ForegroundEffectLayerMetadata::for_list(&list);
        let coverage = ForegroundEffectCoverage::for_list(&list);
        SceneEffect::ForegroundFilter {
            list,
            source_graphic_bounds: source_bounds,
            filtered_bounds,
            nesting_depth: 1,
            coverage,
            future_layer,
        }
    }

    fn proof_recording(plan: &FramePlan) -> GpuPreparedScene {
        let mut recording = anyrender::Scene::new();
        recording.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            Color::from_rgba8(0x20, 0x70, 0xc0, 0xff),
            None,
            &kurbo::RoundedRect::from_rect(kurbo::Rect::new(4.0, 4.0, 52.0, 38.0), 6.0),
            anyrender::AntiAliasing::Enabled,
        );
        GpuPreparedScene {
            document: plan.document,
            revision: plan.scene_revision,
            recording,
            resources: plan.scene.live_resources(),
            effect_plans: collect_effect_plans(&plan.scene),
        }
    }

    fn solid_recording() -> anyrender::Scene {
        let mut recording = anyrender::Scene::new();
        recording.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            Color::from_rgba8(0x20, 0x70, 0xc0, 0xff),
            None,
            &kurbo::Rect::new(4.0, 4.0, 52.0, 38.0),
            anyrender::AntiAliasing::Enabled,
        );
        recording
    }

    fn filtered_solid_recording() -> anyrender::Scene {
        let mut recording = anyrender::Scene::new();
        let clip = kurbo::Rect::new(0.0, 0.0, 64.0, 48.0);
        recording.push_layer(
            peniko::Fill::NonZero,
            BlendMode::default(),
            1.0,
            Affine::IDENTITY,
            &clip,
            Some(Arc::new(anyrender::Filter::new(kurbo::Rect::ZERO))),
            None,
        );
        recording.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            Color::from_rgba8(0x20, 0x70, 0xc0, 0xff),
            None,
            &kurbo::Rect::new(4.0, 4.0, 52.0, 38.0),
            anyrender::AntiAliasing::Enabled,
        );
        recording.pop_layer();
        recording
    }

    fn translucent_recording() -> anyrender::Scene {
        let mut recording = anyrender::Scene::new();
        recording.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            Color::from_rgba8(0xff, 0, 0, 0x80),
            None,
            &kurbo::Rect::new(4.0, 4.0, 40.0, 32.0),
            anyrender::AntiAliasing::Enabled,
        );
        recording.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            Color::from_rgba8(0, 0, 0xff, 0x80),
            None,
            &kurbo::Rect::new(20.0, 12.0, 56.0, 40.0),
            anyrender::AntiAliasing::Enabled,
        );
        recording
    }

    fn image_recording() -> anyrender::Scene {
        let image = ImageBrush::new(ImageData {
            data: Blob::from(vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 128, 255, 255, 255, 0,
            ]),
            format: ImageFormat::Rgba8,
            alpha_type: ImageAlphaType::Alpha,
            width: 2,
            height: 2,
        })
        .with_quality(ImageQuality::Low);
        let mut recording = anyrender::Scene::new();
        recording.draw_image(
            image.as_ref(),
            Affine::translate((8.0, 8.0)) * Affine::scale(12.0),
        );
        recording
    }

    fn filtered_image_recording() -> anyrender::Scene {
        let mut recording = anyrender::Scene::new();
        let clip = kurbo::Rect::new(0.0, 0.0, 64.0, 48.0);
        recording.push_layer(
            peniko::Fill::NonZero,
            BlendMode::default(),
            1.0,
            Affine::IDENTITY,
            &clip,
            Some(Arc::new(anyrender::Filter::new(kurbo::Rect::ZERO))),
            None,
        );
        recording.append_scene(image_recording(), Affine::IDENTITY);
        recording.pop_layer();
        recording
    }

    fn transformed_clipped_recording() -> anyrender::Scene {
        let mut recording = anyrender::Scene::new();
        let clip = kurbo::RoundedRect::from_rect(kurbo::Rect::new(8.0, 6.0, 54.0, 42.0), 7.0);
        recording.push_layer(
            peniko::Fill::NonZero,
            BlendMode::default(),
            0.75,
            Affine::IDENTITY,
            &clip,
            None,
            None,
        );
        recording.fill(
            Fill::NonZero,
            Affine::translate((28.0, 12.0)) * Affine::rotate(0.3),
            Color::from_rgba8(0xf0, 0x90, 0x20, 0xff),
            None,
            &kurbo::Rect::new(-12.0, 0.0, 28.0, 30.0),
            anyrender::AntiAliasing::Enabled,
        );
        recording.pop_layer();
        recording
    }

    fn cpu_pixels(recording: anyrender::Scene, plan: &FramePlan) -> Vec<u8> {
        let scale = f64::from(plan.scale_numerator) / f64::from(plan.scale_denominator);
        render_to_buffer::<VelloCpuImageRenderer, _>(
            |target| target.append_scene(recording, Affine::scale(scale)),
            plan.physical_width,
            plan.physical_height,
        )
    }

    fn gpu_pixels(
        renderer: &mut VelloOffscreenRenderer,
        plan: &FramePlan,
        recording: anyrender::Scene,
    ) -> Vec<u8> {
        let target = RenderTarget {
            width: plan.physical_width,
            height: plan.physical_height,
            pixel_format: PixelFormat::PremultipliedRgba8,
        };
        renderer.create_target(plan.surface, target).unwrap();
        renderer
            .prepare(
                plan,
                GpuPreparedScene {
                    document: plan.document,
                    revision: plan.scene_revision,
                    recording,
                    resources: plan.scene.live_resources(),
                    effect_plans: collect_effect_plans(&plan.scene),
                },
            )
            .unwrap();
        let result = renderer.render(plan, target).unwrap();
        renderer.readback(result).unwrap()
    }

    fn assert_tolerant_pixels(
        expected: &[u8],
        actual: &[u8],
        max_channel_error: u8,
        maximum_differing_percent: f64,
    ) {
        let (observed_error, percentage) = pixel_difference_metrics(expected, actual);
        let mut pixels_exceeding_tolerance = 0usize;
        for (expected, actual) in expected
            .as_chunks::<4>()
            .0
            .iter()
            .zip(actual.as_chunks::<4>().0.iter())
        {
            pixels_exceeding_tolerance += usize::from(
                expected
                    .iter()
                    .zip(actual)
                    .any(|(left, right)| left.abs_diff(*right) > max_channel_error),
            );
        }
        let exceeding_percentage = pixels_exceeding_tolerance as f64 * 100.0
            / (actual.len() / COPY_BYTES_PER_PIXEL as usize) as f64;
        assert!(
            exceeding_percentage <= maximum_differing_percent,
            "{exceeding_percentage:.3}% of pixels exceed the {max_channel_error}-channel tolerance; limit is {maximum_differing_percent:.3}% (observed maximum {observed_error}, all differing pixels {percentage:.3}%)"
        );
    }

    fn pixel_difference_metrics(expected: &[u8], actual: &[u8]) -> (u8, f64) {
        assert_eq!(actual.len(), expected.len());
        let mut differing_pixels = 0usize;
        let mut maximum_error = 0u8;
        for (expected, actual) in expected
            .as_chunks::<4>()
            .0
            .iter()
            .zip(actual.as_chunks::<4>().0.iter())
        {
            let different = expected != actual;
            differing_pixels += usize::from(different);
            maximum_error = maximum_error.max(
                expected
                    .iter()
                    .zip(actual)
                    .map(|(left, right)| left.abs_diff(*right))
                    .max()
                    .unwrap_or(0),
            );
            assert!(actual[0] <= actual[3]);
            assert!(actual[1] <= actual[3]);
            assert!(actual[2] <= actual[3]);
        }
        let percentage =
            differing_pixels as f64 * 100.0 / (actual.len() / COPY_BYTES_PER_PIXEL as usize) as f64;
        (maximum_error, percentage)
    }

    fn text_svg_document_proof(filter: Option<&str>, serial: u64) -> (FramePlan, CpuPreparedScene) {
        // Keep the opaque fill *inside* the filter as in the original proof.
        // Blitz #1605 now propagates body background to a transparent canvas
        // without painting it twice; this scene needs both distinct fills.
        text_svg_canvas(filter, serial, "html{background:#182030}")
    }

    #[test]
    fn body_background_propagation_distinguishes_canvas_from_filtered_source() {
        let sample = |css| {
            let (plan, prepared) = text_svg_canvas(Some("invert(1)"), 92, css);
            let pixels = cpu_reference_pixels(&plan, prepared);
            let i = (12 * 128 + 90) * 4;
            <[u8; 4]>::try_from(&pixels[i..i + 4]).unwrap()
        };
        assert_eq!(sample(""), [24, 32, 48, 255]);
        assert_eq!(sample("html{background:#182030}"), [231, 223, 207, 255]);
    }

    fn text_svg_canvas(
        filter: Option<&str>,
        serial: u64,
        canvas: &str,
    ) -> (FramePlan, CpuPreparedScene) {
        let viewport = ViewportSpec {
            logical_width: 128,
            logical_height: 72,
            ..ViewportSpec::default()
        };
        let filter = filter
            .map(|filter| format!("filter:{filter};"))
            .unwrap_or_default();
        let html = format!(
            "<!doctype html><html><head><style>{canvas}body{{margin:0;background:#182030;color:white;font:16px sans-serif;{filter}}}p{{margin:4px;box-shadow:3px 2px 1px rgb(0 0 0 / 50%)}}svg{{width:32px;height:32px}}</style></head><body><p>GPU text</p><svg viewBox=\"0 0 32 32\"><circle cx=\"16\" cy=\"16\" r=\"12\" fill=\"#40c080\"/></svg></body></html>"
        );
        let mut document = HtmlDocument::from_html(
            &html,
            DocumentConfig {
                viewport: Some(Viewport::new(128, 72, 1.0, ColorScheme::Dark)),
                html_parser_provider: Some(Arc::new(HtmlProvider)),
                style_threading: StyleThreading::Sequential,
                ..DocumentConfig::default()
            },
        );
        document.set_incremental_layout(true);
        document.resolve_at_time_origin();
        let identities = crate::identity::IdentityRegistry::from_document(&document);
        let svg_slot = document.query_selector("svg").unwrap().unwrap();
        let svg_identity = identities.identity_for_slot(&document, svg_slot).unwrap();
        let document_identity = ExperimentalDocumentIdentity { serial };
        let revision = SceneRevision(1);
        let mut scene = super::super::build_retained_scene(
            &document,
            &identities,
            document_identity,
            revision,
            viewport,
        )
        .unwrap();
        assert!(
            scene
                .nodes
                .iter()
                .any(|node| node.kind == SceneNodeKind::TextRun)
        );
        let svg_resource = SceneResourceId {
            owner: ResourceOwner::Document(document_identity),
            kind: ResourceKind::Svg,
            key: SceneResourceKey::Dom {
                slot: svg_identity.slot,
                generation: svg_identity.generation,
            },
        };
        let svg_node = scene
            .nodes
            .iter_mut()
            .find(|node| node.id.dom == Some(svg_identity))
            .unwrap();
        svg_node.kind = SceneNodeKind::Svg;
        svg_node.resource = Some((svg_resource.clone(), SceneResourceVersion(1)));
        scene.resources.push(SceneResource {
            id: svg_resource,
            version: SceneResourceVersion(1),
            lifecycle: ResourceLifecycle::Ready,
            diagnostic_key: "inline-svg-proof".into(),
            byte_len: None,
        });
        scene
            .resources
            .sort_by(|left, right| left.id.cmp(&right.id));
        let plan = FramePlan {
            surface: RenderSurfaceId {
                instance: 16,
                generation: 1,
            },
            document: document_identity,
            scene_revision: revision,
            prior_scene_revision: None,
            logical_width: viewport.logical_width,
            logical_height: viewport.logical_height,
            physical_width: viewport.logical_width,
            physical_height: viewport.logical_height,
            scale_numerator: 120,
            scale_denominator: 120,
            pixel_format: PixelFormat::PremultipliedRgba8,
            clear: true,
            scene: Arc::new(scene),
            delta: SceneDelta {
                from_revision: None,
                to_revision: revision,
                changes: vec![],
                resource_changes: vec![],
                full_scene_replacement: true,
                unchanged_nodes: 0,
            },
            damage: DamageRegion::Full,
            reasons: FrameReasonSet::from([FrameReason::InitialPresentation]),
            full_repaint: true,
            presentation_eligible: true,
        };
        let prepared = super::super::cpu::prepare_scene(&mut document, revision, viewport).unwrap();
        (plan, prepared)
    }

    pub(super) fn color_filter_document_proof(
        filter: &str,
        child_filter: Option<&str>,
        serial: u64,
        scale_numerator: u32,
    ) -> (FramePlan, CpuPreparedScene) {
        let logical_width = 48;
        let logical_height = 40;
        let physical_width =
            (u64::from(logical_width) * u64::from(scale_numerator)).div_ceil(120) as u32;
        let physical_height =
            (u64::from(logical_height) * u64::from(scale_numerator)).div_ceil(120) as u32;
        let viewport = ViewportSpec {
            logical_width,
            logical_height,
            ..ViewportSpec::default()
        };
        let child_filter = child_filter
            .map(|filter| format!("filter:{filter};"))
            .unwrap_or_default();
        let html = format!(
            "<!doctype html><html><head><style>html,body{{margin:0;background:transparent}}#box{{position:absolute;left:8px;top:8px;width:24px;height:20px;background:rgb(64 128 192 / 75%);border:2px solid #e08040;filter:{filter}}}#child{{width:8px;height:8px;background:#40c080;{child_filter}}}</style></head><body><div id=\"box\"><div id=\"child\"></div></div></body></html>"
        );
        let mut document = HtmlDocument::from_html(
            &html,
            DocumentConfig {
                viewport: Some(Viewport::new(
                    logical_width,
                    logical_height,
                    1.0,
                    ColorScheme::Dark,
                )),
                html_parser_provider: Some(Arc::new(HtmlProvider)),
                style_threading: StyleThreading::Sequential,
                ..DocumentConfig::default()
            },
        );
        document.set_incremental_layout(true);
        document.resolve_at_time_origin();
        let identities = crate::identity::IdentityRegistry::from_document(&document);
        let document_identity = ExperimentalDocumentIdentity { serial };
        let revision = SceneRevision(1);
        let scene = super::super::build_retained_scene(
            &document,
            &identities,
            document_identity,
            revision,
            viewport,
        )
        .expect("retained filter scene");
        assert!(scene.nodes.iter().any(|node| {
            node.effects
                .iter()
                .any(|effect| matches!(effect, SceneEffect::ForegroundFilter { .. }))
        }));
        let plan = FramePlan {
            surface: RenderSurfaceId {
                instance: serial,
                generation: 1,
            },
            document: document_identity,
            scene_revision: revision,
            prior_scene_revision: None,
            logical_width,
            logical_height,
            physical_width,
            physical_height,
            scale_numerator,
            scale_denominator: 120,
            pixel_format: PixelFormat::PremultipliedRgba8,
            clear: true,
            scene: Arc::new(scene),
            delta: SceneDelta {
                from_revision: None,
                to_revision: revision,
                changes: vec![],
                resource_changes: vec![],
                full_scene_replacement: true,
                unchanged_nodes: 0,
            },
            damage: DamageRegion::Full,
            reasons: FrameReasonSet::from([FrameReason::InitialPresentation]),
            full_repaint: true,
            presentation_eligible: true,
        };
        let prepared = super::super::cpu::prepare_scene(&mut document, revision, viewport)
            .expect("record color-filter scene");
        (plan, prepared)
    }

    fn cpu_reference_pixels(plan: &FramePlan, prepared: CpuPreparedScene) -> Vec<u8> {
        let target = RenderTarget {
            width: plan.physical_width,
            height: plan.physical_height,
            pixel_format: PixelFormat::PremultipliedRgba8,
        };
        let mut renderer = CpuReferenceRenderer::default();
        renderer.create_target(plan.surface, target).unwrap();
        renderer.prepare(plan, prepared).unwrap();
        let result = renderer.render(plan, target).unwrap();
        renderer.readback(result).unwrap()
    }

    #[test]
    fn coverage_profile_runs_all_bounded_foreground_filters_natively() {
        let surface = RenderSurfaceId {
            instance: 1,
            generation: 1,
        };
        assert_eq!(
            VelloOffscreenRenderer::coverage(&proof_plan(surface, None)).unwrap(),
            GpuCoverage::Native
        );
        assert_eq!(
            VelloOffscreenRenderer::coverage(&proof_plan(
                surface,
                Some(modeled_foreground_filter(1.1))
            ))
            .unwrap(),
            GpuCoverage::Native
        );
        assert_eq!(
            VelloOffscreenRenderer::coverage(&proof_plan(surface, Some(modeled_blur_filter(2.0))))
                .unwrap(),
            GpuCoverage::Native
        );
        assert_eq!(
            VelloOffscreenRenderer::coverage(&proof_plan(
                surface,
                Some(modeled_drop_shadow_filter())
            ))
            .unwrap(),
            GpuCoverage::Native
        );
        for filter in [
            "blur(4px) drop-shadow(4px 4px 4px black)",
            "drop-shadow(4px 4px 4px black) blur(4px)",
            "brightness(2) blur(4px) drop-shadow(4px 4px black)",
        ] {
            let (plan, _) = color_filter_document_proof(filter, None, 92_000, 120);
            assert_eq!(
                VelloOffscreenRenderer::coverage(&plan).unwrap(),
                GpuCoverage::Native
            );
        }
    }

    #[test]
    fn every_retained_kind_has_an_explicit_backend_classification() {
        for kind in [
            SceneNodeKind::SurfaceClear,
            SceneNodeKind::Box,
            SceneNodeKind::TextRun,
            SceneNodeKind::Svg,
            SceneNodeKind::UnavailableImage,
        ] {
            assert_eq!(node_coverage(kind), GpuCoverage::Native);
        }
        assert_eq!(
            node_coverage(SceneNodeKind::RasterImage),
            GpuCoverage::HybridResource
        );
        for effect in [
            SceneEffect::Opacity { value: 0.5 },
            SceneEffect::Clip {
                bounds: LogicalRect {
                    x: 0.0,
                    y: 0.0,
                    width: 1.0,
                    height: 1.0,
                },
                rounded: None,
            },
            SceneEffect::Transform {
                coefficients: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            },
            SceneEffect::BackgroundLayers { signature: 1 },
            SceneEffect::BoxShadows {
                signature: 2,
                conservative_full_bounds: true,
            },
        ] {
            assert_eq!(effect_coverage(&effect), GpuCoverage::Native);
        }
        assert_eq!(
            effect_coverage(&modeled_foreground_filter(1.1)),
            GpuCoverage::Native
        );
        assert_eq!(
            effect_coverage(&modeled_blur_filter(2.0)),
            GpuCoverage::Native
        );
        assert_eq!(
            effect_coverage(&modeled_drop_shadow_filter()),
            GpuCoverage::Native
        );
        assert_eq!(
            effect_coverage(&SceneEffect::BackdropFilter {
                signature: 4,
                conservative_full_bounds: true,
            }),
            GpuCoverage::CpuFrameFallback
        );
        assert_eq!(
            effect_coverage(&modeled_foreground_filter(1.0)),
            GpuCoverage::Native
        );
        assert_eq!(
            effect_coverage(&modeled_blur_filter(0.0)),
            GpuCoverage::Native
        );
        assert_eq!(
            effect_coverage(&SceneEffect::RejectedForegroundFilter {
                id: ForegroundEffectId::for_node(
                    ExperimentalDocumentIdentity { serial: 41 },
                    ExperimentalNodeIdentity {
                        slot: blitz_dom::NodeId::from_u64(2),
                        generation: 7,
                    },
                ),
                reason: crate::render::ForegroundEffectRejection::FactorRange,
            }),
            GpuCoverage::Native
        );
    }

    #[test]
    fn cache_is_neutral_versioned_bounded_and_generation_safe() {
        let surface = RenderSurfaceId {
            instance: 1,
            generation: 1,
        };
        let mut plan = proof_plan(surface, None);
        plan.scene = Arc::new(RetainedScene {
            resources: vec![SceneResource {
                id: SceneResourceId {
                    owner: ResourceOwner::Document(plan.document),
                    kind: ResourceKind::RasterImage,
                    key: SceneResourceKey::Dom {
                        slot: blitz_dom::NodeId::from_u64(2),
                        generation: 7,
                    },
                },
                version: SceneResourceVersion(1),
                lifecycle: ResourceLifecycle::Ready,
                diagnostic_key: "proof-image".into(),
                byte_len: Some(128),
            }],
            ..(*plan.scene).clone()
        });
        let mut cache = GpuResourceCache::default();
        let mut statistics = GpuStatistics::default();
        cache
            .prepare(DeviceGeneration(1), &plan, &mut statistics)
            .unwrap();
        cache
            .prepare(DeviceGeneration(1), &plan, &mut statistics)
            .unwrap();
        assert_eq!(statistics.resource_admissions, 1);
        assert_eq!(statistics.cache_hits, 1);
        assert_eq!(cache.bytes, 128);

        Arc::make_mut(&mut plan.scene).resources[0].version = SceneResourceVersion(2);
        cache
            .prepare(DeviceGeneration(1), &plan, &mut statistics)
            .unwrap();
        assert_eq!(statistics.resource_admissions, 2);
        assert_eq!(cache.entries.len(), 1);

        // Same document, low slot bits, resource version and shell generation:
        // only the engine's version changes. It must never hit stale metadata.
        let new_key = SceneResourceKey::Dom {
            slot: blitz_dom::NodeId::from_u64((1_u64 << 32) | 2),
            generation: 7,
        };
        let wire = serde_json::to_vec(&new_key).unwrap();
        assert_eq!(
            serde_json::from_slice::<SceneResourceKey>(&wire).unwrap(),
            new_key
        );
        Arc::make_mut(&mut plan.scene).resources[0].id.key = new_key;
        cache
            .prepare(DeviceGeneration(1), &plan, &mut statistics)
            .unwrap();
        assert_eq!(statistics.resource_admissions, 3);
        assert_eq!(statistics.cache_hits, 1);
        assert_eq!(cache.entries.len(), 2);
        cache.clear();
        assert!(cache.entries.is_empty());
        assert_eq!(cache.bytes, 0);
    }

    #[test]
    fn modeled_cache_plan_and_target_stress_remains_bounded() {
        let surface = RenderSurfaceId {
            instance: 2,
            generation: 1,
        };
        let mut plan = proof_plan(surface, None);
        plan.scene = Arc::new(RetainedScene {
            resources: vec![SceneResource {
                id: SceneResourceId {
                    owner: ResourceOwner::Document(plan.document),
                    kind: ResourceKind::RasterImage,
                    key: SceneResourceKey::Dom {
                        slot: blitz_dom::NodeId::from_u64(3),
                        generation: 1,
                    },
                },
                version: SceneResourceVersion(1),
                lifecycle: ResourceLifecycle::Ready,
                diagnostic_key: "stress-image".into(),
                byte_len: Some(128),
            }],
            ..(*plan.scene).clone()
        });
        let mut cache = GpuResourceCache::default();
        let mut statistics = GpuStatistics::default();
        cache
            .prepare(DeviceGeneration(1), &plan, &mut statistics)
            .unwrap();

        for _ in 0..1_000 {
            cache
                .prepare(DeviceGeneration(1), &plan, &mut statistics)
                .unwrap();
            assert_eq!(
                VelloOffscreenRenderer::coverage(&plan).unwrap(),
                GpuCoverage::Native
            );
        }
        for version in 2..=501 {
            Arc::make_mut(&mut plan.scene).resources[0].version = SceneResourceVersion(version);
            cache
                .prepare(DeviceGeneration(1), &plan, &mut statistics)
                .unwrap();
        }

        let info = BackendInfo {
            name: "modeled".into(),
            backend: "Vulkan".into(),
            device_type: "Cpu".into(),
            driver: "modeled".into(),
            max_texture_dimension_2d: 4096,
            max_buffer_size: MAX_GPU_TARGET_BYTES,
            adapter_selection_micros: 0,
            device_creation_micros: 0,
            pipeline_creation_micros: 0,
        };
        for side in 1..=100 {
            validate_target(
                RenderTarget {
                    width: side,
                    height: side,
                    pixel_format: PixelFormat::PremultipliedRgba8,
                },
                &info,
            )
            .unwrap();
        }

        assert_eq!(statistics.resource_admissions, 501);
        assert_eq!(statistics.cache_hits, 1_000);
        assert_eq!(cache.entries.len(), 1);
        assert_eq!(cache.bytes, 128);
    }

    #[test]
    fn full_cache_retirement_indexes_versions_once_and_preserves_other_documents() {
        let mut plan = proof_plan(
            RenderSurfaceId {
                instance: 3,
                generation: 1,
            },
            None,
        );
        let owner = plan.document;
        Arc::make_mut(&mut plan.scene).resources = (0..MAX_GPU_CACHE_ENTRIES)
            .map(|slot| SceneResource {
                id: SceneResourceId {
                    owner: ResourceOwner::Document(owner),
                    kind: ResourceKind::RasterImage,
                    key: SceneResourceKey::Dom {
                        slot: blitz_dom::NodeId::from_u64(slot as u64),
                        generation: 1,
                    },
                },
                version: SceneResourceVersion(1),
                lifecycle: ResourceLifecycle::Ready,
                diagnostic_key: "indexed-cache-test".into(),
                byte_len: Some(4),
            })
            .collect();
        let mut cache = GpuResourceCache::default();
        let mut stats = GpuStatistics::default();
        cache
            .prepare(DeviceGeneration(1), &plan, &mut stats)
            .unwrap();
        cache
            .prepare(DeviceGeneration(1), &plan, &mut stats)
            .unwrap();
        assert_eq!(cache.entries.len(), MAX_GPU_CACHE_ENTRIES);
        assert_eq!(stats.cache_hits, MAX_GPU_CACHE_ENTRIES as u64);
        let removed = Arc::make_mut(&mut plan.scene).resources.pop().unwrap();
        for resource in &mut Arc::make_mut(&mut plan.scene).resources {
            resource.version = SceneResourceVersion(2);
        }
        cache
            .prepare(DeviceGeneration(1), &plan, &mut stats)
            .unwrap();
        assert_eq!(cache.entries.len(), MAX_GPU_CACHE_ENTRIES);
        assert!(
            cache
                .entries
                .keys()
                .any(|key| key.id == removed.id && key.version == SceneResourceVersion(1))
        );
        assert_eq!(cache.bytes, (MAX_GPU_CACHE_ENTRIES * 4) as u64);
        cache
            .prepare(DeviceGeneration(2), &plan, &mut stats)
            .unwrap();
        assert_eq!(cache.entries.len(), MAX_GPU_CACHE_ENTRIES - 1);
        assert!(
            cache
                .entries
                .keys()
                .all(|key| key.device == DeviceGeneration(2)
                    && key.version == SceneResourceVersion(2))
        );
    }

    #[test]
    fn target_validation_rejects_zero_and_oversized_targets() {
        let info = BackendInfo {
            name: "modeled".into(),
            backend: "Vulkan".into(),
            device_type: "Cpu".into(),
            driver: "modeled".into(),
            max_texture_dimension_2d: 4096,
            max_buffer_size: MAX_GPU_TARGET_BYTES,
            adapter_selection_micros: 0,
            device_creation_micros: 0,
            pipeline_creation_micros: 0,
        };
        assert_eq!(
            validate_target(
                RenderTarget {
                    width: 0,
                    height: 1,
                    pixel_format: PixelFormat::PremultipliedRgba8,
                },
                &info
            )
            .unwrap_err()
            .kind,
            BackendErrorKind::TargetAllocation
        );
        assert_eq!(
            validate_target(
                RenderTarget {
                    width: 4097,
                    height: 1,
                    pixel_format: PixelFormat::PremultipliedRgba8,
                },
                &info
            )
            .unwrap_err()
            .kind,
            BackendErrorKind::TargetAllocation
        );
        let wide_info = BackendInfo {
            max_texture_dimension_2d: 131_072,
            ..info.clone()
        };
        assert!(
            validate_target(
                RenderTarget {
                    width: 65_280,
                    height: 1,
                    pixel_format: PixelFormat::PremultipliedRgba8,
                },
                &wide_info
            )
            .is_ok()
        );
        assert_eq!(
            validate_target(
                RenderTarget {
                    width: 65_281,
                    height: 1,
                    pixel_format: PixelFormat::PremultipliedRgba8,
                },
                &wide_info
            )
            .unwrap_err()
            .kind,
            BackendErrorKind::TargetAllocation
        );
        assert!(
            validate_target(
                RenderTarget {
                    width: 1,
                    height: 65_532,
                    pixel_format: PixelFormat::PremultipliedRgba8,
                },
                &wide_info
            )
            .is_ok()
        );
        assert_eq!(
            validate_target(
                RenderTarget {
                    width: 1,
                    height: 65_533,
                    pixel_format: PixelFormat::PremultipliedRgba8,
                },
                &wide_info
            )
            .unwrap_err()
            .kind,
            BackendErrorKind::TargetAllocation
        );
    }

    #[test]
    fn reset_invalidates_targets_resources_and_device_generation() {
        let mut cache = GpuResourceCache {
            bytes: 64,
            ..GpuResourceCache::default()
        };
        cache.clear();
        assert_eq!(cache.bytes, 0);
        assert_eq!(
            merge_coverage(GpuCoverage::Native, GpuCoverage::HybridResource),
            GpuCoverage::HybridResource
        );
        assert_eq!(
            merge_coverage(GpuCoverage::HybridResource, GpuCoverage::CpuFrameFallback),
            GpuCoverage::CpuFrameFallback
        );
    }

    #[test]
    fn pixel_tolerance_preserves_premultiplied_alpha_invariant() {
        let pixels = vec![64, 32, 16, 128, 0, 0, 0, 0];
        assert_tolerant_pixels(&pixels, &pixels, 0, 0.0);
    }

    #[test]
    fn readback_color_conversion_is_canonical_and_bounded() {
        let mut pixels = vec![
            0, 0, 0, 255, 255, 255, 255, 255, 255, 0, 0, 128, 255, 255, 255, 0,
        ];
        premultiply_rgba8_in_place(&mut pixels);
        assert_eq!(
            pixels,
            vec![0, 0, 0, 255, 255, 255, 255, 255, 128, 0, 0, 128, 0, 0, 0, 0]
        );
    }

    #[test]
    fn validation_cpu_reference() {
        let trace = validation::Trace::reference(false);
        let plan = proof_plan(
            RenderSurfaceId {
                instance: 20,
                generation: 2,
            },
            None,
        );
        let pixels = cpu_reference_pixels(
            &plan,
            CpuPreparedScene {
                revision: plan.scene_revision,
                recording: solid_recording(),
            },
        );
        trace.cpu(0, None);
        assert_eq!(pixels, cpu_pixels(solid_recording(), &plan));
    }

    #[test]
    fn modeled_adapter_absence_preserves_complete_cpu_fallback() {
        let plan = proof_plan(
            RenderSurfaceId {
                instance: 20,
                generation: 2,
            },
            None,
        );
        let mut renderer =
            OffscreenRenderer::modeled_unavailable(BackendErrorKind::AdapterUnavailable);
        let expected = cpu_pixels(solid_recording(), &plan);
        let (pixels, path) = renderer
            .render(
                &plan,
                RenderTarget {
                    width: plan.physical_width,
                    height: plan.physical_height,
                    pixel_format: PixelFormat::PremultipliedRgba8,
                },
                CpuPreparedScene {
                    revision: plan.scene_revision,
                    recording: solid_recording(),
                },
            )
            .unwrap();
        assert_eq!(path, RenderPath::CpuFallback);
        assert_eq!(
            renderer.last_gpu_error(),
            Some(BackendErrorKind::AdapterUnavailable)
        );
        assert_eq!(pixels, expected);
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_offscreen_proof_renders_reads_back_and_shares_device() {
        let initialization_started = Instant::now();
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        let initialization_elapsed = initialization_started.elapsed();
        let rendering_started = Instant::now();
        let surface_a = RenderSurfaceId {
            instance: 10,
            generation: 1,
        };
        let surface_b = RenderSurfaceId {
            instance: 11,
            generation: 1,
        };
        let plan_a = proof_plan(surface_a, None);
        let exact_recording = solid_recording();
        let cpu_comparison_started = Instant::now();
        let expected = cpu_pixels(exact_recording.clone(), &plan_a);
        let cpu_comparison_elapsed = cpu_comparison_started.elapsed();
        let exact_target = RenderTarget {
            width: plan_a.physical_width,
            height: plan_a.physical_height,
            pixel_format: PixelFormat::PremultipliedRgba8,
        };
        let first_target_started = Instant::now();
        renderer
            .create_target(plan_a.surface, exact_target)
            .unwrap();
        let first_target_elapsed = first_target_started.elapsed();
        renderer
            .prepare(
                &plan_a,
                GpuPreparedScene {
                    document: plan_a.document,
                    revision: plan_a.scene_revision,
                    recording: exact_recording,
                    resources: plan_a.scene.live_resources(),
                    effect_plans: collect_effect_plans(&plan_a.scene),
                },
            )
            .unwrap();
        let primitive_render_started = Instant::now();
        let result = renderer.render(&plan_a, exact_target).unwrap();
        let primitive_render_elapsed = primitive_render_started.elapsed();
        let primitive_contract_readback_started = Instant::now();
        let pixels = renderer.readback(result).unwrap();
        let primitive_contract_readback_elapsed = primitive_contract_readback_started.elapsed();
        assert_eq!(pixels, expected);
        let offset = (10 * 64 + 10) * 4;
        assert_eq!(&pixels[offset..offset + 4], &[0x20, 0x70, 0xc0, 0xff]);
        assert_eq!(&pixels[..4], &[0, 0, 0, 0]);

        let mut plan_b = proof_plan(surface_b, None);
        plan_b.physical_width = 80;
        plan_b.physical_height = 60;
        plan_b.scale_numerator = 150;
        let rounded = proof_recording(&plan_b).recording;
        let expected = cpu_pixels(rounded.clone(), &plan_b);
        let pixels = gpu_pixels(&mut renderer, &plan_b, rounded);
        assert_tolerant_pixels(&expected, &pixels, 3, 1.0);
        plan_b.physical_width = 96;
        plan_b.physical_height = 72;
        plan_b.scale_numerator = 180;
        let rounded = proof_recording(&plan_b).recording;
        let expected = cpu_pixels(rounded.clone(), &plan_b);
        let resized_target = RenderTarget {
            width: plan_b.physical_width,
            height: plan_b.physical_height,
            pixel_format: PixelFormat::PremultipliedRgba8,
        };
        renderer
            .resize_target(plan_b.surface, resized_target)
            .unwrap();
        renderer
            .prepare(
                &plan_b,
                GpuPreparedScene {
                    document: plan_b.document,
                    revision: plan_b.scene_revision,
                    recording: rounded,
                    resources: plan_b.scene.live_resources(),
                    effect_plans: collect_effect_plans(&plan_b.scene),
                },
            )
            .unwrap();
        let result = renderer.render(&plan_b, resized_target).unwrap();
        let pixels = renderer.readback(result).unwrap();
        assert_tolerant_pixels(&expected, &pixels, 3, 1.0);

        let surface_c = RenderSurfaceId {
            instance: 12,
            generation: 1,
        };
        let mut hybrid_plan = proof_plan(surface_c, None);
        let image_id = SceneResourceId {
            owner: ResourceOwner::Package {
                generation: 7,
                package_id: "org.example.controls".into(),
            },
            kind: ResourceKind::RasterImage,
            key: SceneResourceKey::ComponentRaster {
                path: "assets/status-icon.png".into(),
            },
        };
        {
            let scene = Arc::make_mut(&mut hybrid_plan.scene);
            scene.nodes[1].kind = SceneNodeKind::RasterImage;
            scene.nodes[1].resource = Some((image_id.clone(), SceneResourceVersion(1)));
            scene.resources.push(SceneResource {
                id: image_id,
                version: SceneResourceVersion(1),
                lifecycle: ResourceLifecycle::Ready,
                diagnostic_key: "component-raster-hybrid-proof".into(),
                byte_len: Some(16),
            });
        }
        assert_eq!(
            VelloOffscreenRenderer::coverage(&hybrid_plan).unwrap(),
            GpuCoverage::HybridResource
        );
        let image = image_recording();
        let expected = cpu_pixels(image.clone(), &hybrid_plan);
        let hybrid_upload_started = Instant::now();
        let pixels = gpu_pixels(&mut renderer, &hybrid_plan, image.clone());
        let hybrid_upload_elapsed = hybrid_upload_started.elapsed();
        assert_tolerant_pixels(&expected, &pixels, 4, 3.0);
        let hybrid_cache_hit_started = Instant::now();
        let pixels = gpu_pixels(&mut renderer, &hybrid_plan, image);
        let hybrid_cache_hit_elapsed = hybrid_cache_hit_started.elapsed();
        assert_tolerant_pixels(&expected, &pixels, 4, 3.0);
        assert_eq!(renderer.statistics.cache_hits, 1);

        let surface_d = RenderSurfaceId {
            instance: 13,
            generation: 1,
        };
        let alpha_plan = proof_plan(surface_d, None);
        let alpha = translucent_recording();
        let expected = cpu_pixels(alpha.clone(), &alpha_plan);
        let pixels = gpu_pixels(&mut renderer, &alpha_plan, alpha);
        assert_tolerant_pixels(&expected, &pixels, 3, 1.0);

        let surface_e = RenderSurfaceId {
            instance: 15,
            generation: 1,
        };
        let mut transform_plan = proof_plan(surface_e, None);
        Arc::make_mut(&mut transform_plan.scene).nodes[1]
            .effects
            .extend([
                SceneEffect::Opacity { value: 0.75 },
                SceneEffect::Transform {
                    coefficients: [1.0, 0.0, 0.0, 1.0, 28.0, 12.0],
                },
                SceneEffect::Clip {
                    bounds: LogicalRect {
                        x: 8.0,
                        y: 6.0,
                        width: 46.0,
                        height: 36.0,
                    },
                    rounded: None,
                },
            ]);
        let transformed = transformed_clipped_recording();
        let expected = cpu_pixels(transformed.clone(), &transform_plan);
        let pixels = gpu_pixels(&mut renderer, &transform_plan, transformed);
        assert_tolerant_pixels(&expected, &pixels, 4, 2.0);

        let (mut text_svg_plan, text_svg_prepared) = text_svg_document_proof(None, 77);
        let component_svg_id = SceneResourceId {
            owner: ResourceOwner::Package {
                generation: 7,
                package_id: "org.example.controls".into(),
            },
            kind: ResourceKind::Svg,
            key: SceneResourceKey::ComponentSvg {
                path: "assets/status-symbol.svg".into(),
            },
        };
        {
            let scene = Arc::make_mut(&mut text_svg_plan.scene);
            let prior_svg_id = scene
                .resources
                .iter()
                .find(|resource| resource.id.kind == ResourceKind::Svg)
                .map(|resource| resource.id.clone())
                .unwrap();
            for node in &mut scene.nodes {
                if node
                    .resource
                    .as_ref()
                    .is_some_and(|(id, _)| *id == prior_svg_id)
                {
                    node.resource = Some((component_svg_id.clone(), SceneResourceVersion(1)));
                }
            }
            let svg_resource = scene
                .resources
                .iter_mut()
                .find(|resource| resource.id == prior_svg_id)
                .unwrap();
            svg_resource.id = component_svg_id;
            svg_resource.diagnostic_key = "component-svg-hardware-proof".into();
            scene
                .resources
                .sort_by(|left, right| left.id.cmp(&right.id));
        }
        let expected = cpu_pixels(text_svg_prepared.recording.clone(), &text_svg_plan);
        let component_svg_uploads = renderer.statistics.resource_admissions;
        let component_svg_hits = renderer.statistics.cache_hits;
        let pixels = gpu_pixels(
            &mut renderer,
            &text_svg_plan,
            text_svg_prepared.recording.clone(),
        );
        assert_tolerant_pixels(&expected, &pixels, 8, 8.0);
        assert!(renderer.statistics.resource_admissions > component_svg_uploads);
        let pixels = gpu_pixels(&mut renderer, &text_svg_plan, text_svg_prepared.recording);
        assert_tolerant_pixels(&expected, &pixels, 8, 8.0);
        assert!(renderer.statistics.cache_hits > component_svg_hits);

        let fallback_surface = RenderSurfaceId {
            instance: 14,
            generation: 1,
        };
        let fallback_plan = proof_plan(fallback_surface, Some(modeled_foreground_filter(1.1)));
        let mut facade = OffscreenRenderer::new(false);
        let prepared = CpuPreparedScene {
            revision: fallback_plan.scene_revision,
            recording: filtered_solid_recording(),
        };
        let expected = cpu_reference_pixels(&fallback_plan, prepared.clone());
        let (pixels, path) = facade
            .render(
                &fallback_plan,
                RenderTarget {
                    width: 64,
                    height: 48,
                    pixel_format: PixelFormat::PremultipliedRgba8,
                },
                prepared,
            )
            .unwrap();
        assert_eq!(path, RenderPath::Gpu);
        assert_tolerant_pixels(&expected, &pixels, 2, 1.0);
        let statistics = facade.gpu.as_ref().unwrap().statistics();
        assert_eq!(statistics.gpu_color_filter_passes, 1);
        assert_eq!(statistics.gpu_color_filter_operation_uploads, 1);

        let blur_surface = RenderSurfaceId {
            instance: 15,
            generation: 1,
        };
        let blur_plan = proof_plan(blur_surface, Some(modeled_blur_filter(2.0)));
        let prepared = CpuPreparedScene {
            revision: blur_plan.scene_revision,
            recording: filtered_solid_recording(),
        };
        let (blurred, path) = facade
            .render(
                &blur_plan,
                RenderTarget {
                    width: 64,
                    height: 48,
                    pixel_format: PixelFormat::PremultipliedRgba8,
                },
                prepared,
            )
            .unwrap();
        assert_eq!(path, RenderPath::Gpu);
        assert!(blurred[3] > 0);
        assert!(blurred[0] <= blurred[3]);
        assert!(blurred[1] <= blurred[3]);
        assert!(blurred[2] <= blurred[3]);

        let shadow_surface = RenderSurfaceId {
            instance: 16,
            generation: 1,
        };
        let shadow_plan = proof_plan(shadow_surface, Some(modeled_drop_shadow_filter()));
        let prepared = CpuPreparedScene {
            revision: shadow_plan.scene_revision,
            recording: filtered_solid_recording(),
        };
        let expected = cpu_reference_pixels(&shadow_plan, prepared.clone());
        let (shadowed, path) = facade
            .render(
                &shadow_plan,
                RenderTarget {
                    width: 64,
                    height: 48,
                    pixel_format: PixelFormat::PremultipliedRgba8,
                },
                prepared,
            )
            .unwrap();
        assert_eq!(path, RenderPath::Gpu);
        assert_tolerant_pixels(&expected, &shadowed, 3, 0.0);
        let gpu = facade.gpu.as_mut().unwrap();
        assert!(gpu.shadow_effect_pipelines.is_some());
        assert!(gpu.statistics.gpu_shadow_composition_passes > 0);
        let shadow_resets = gpu.statistics.gpu_shadow_device_resets;
        gpu.reset().unwrap();
        assert!(gpu.shadow_effect_pipelines.is_none());
        assert_eq!(
            gpu.statistics.gpu_shadow_device_resets,
            shadow_resets.saturating_add(1)
        );

        assert_eq!(renderer.targets.len(), 6);
        assert_eq!(renderer.statistics.frames_rendered, 9);
        assert!(!renderer.info.name.is_empty());

        let old_generation = renderer.device_generation;
        renderer.reset().unwrap();
        assert!(renderer.targets.is_empty());
        assert_eq!(renderer.cache_usage(), (0, 0));
        assert!(renderer.device_generation > old_generation);
        renderer.prepare(&plan_a, proof_recording(&plan_a)).unwrap();
        let stale = renderer
            .render(
                &plan_a,
                RenderTarget {
                    width: 64,
                    height: 48,
                    pixel_format: PixelFormat::PremultipliedRgba8,
                },
            )
            .unwrap_err();
        assert_eq!(stale.kind, BackendErrorKind::StaleGeneration);
        let final_target = RenderTarget {
            width: plan_a.physical_width,
            height: plan_a.physical_height,
            pixel_format: PixelFormat::PremultipliedRgba8,
        };
        renderer
            .create_target(plan_a.surface, final_target)
            .unwrap();
        renderer
            .prepare(
                &plan_a,
                GpuPreparedScene {
                    document: plan_a.document,
                    revision: plan_a.scene_revision,
                    recording: solid_recording(),
                    resources: plan_a.scene.live_resources(),
                    effect_plans: collect_effect_plans(&plan_a.scene),
                },
            )
            .unwrap();
        let final_render_started = Instant::now();
        let result = renderer.render(&plan_a, final_target).unwrap();
        let final_render_elapsed = final_render_started.elapsed();
        let final_readback_started = Instant::now();
        let pixels = renderer.readback(result).unwrap();
        let final_readback_elapsed = final_readback_started.elapsed();
        assert_eq!(pixels.len(), 64 * 48 * 4);
        let observed_threads = std::fs::read_dir("/proc/self/task")
            .map(|entries| entries.count())
            .unwrap_or(0);
        let observed_file_descriptors = std::fs::read_dir("/proc/self/fd")
            .map(|entries| entries.count())
            .unwrap_or(0);
        let observed_rss_kib = std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|status| {
                status
                    .lines()
                    .find_map(|line| line.strip_prefix("VmRSS:"))
                    .and_then(|value| value.split_ascii_whitespace().next())
                    .and_then(|value| value.parse::<u64>().ok())
            })
            .unwrap_or(0);
        eprintln!(
            "backend={GPU_BACKEND_NAME} version={GPU_BACKEND_VERSION} adapter={} api={} device_type={} driver={} required_features=empty texture=Rgba8Unorm targets=64x48,80x60,96x72 coverage=native+hybrid+gpu-facade comparison=pass max_texture={} max_buffer={} init_us={} adapter_us={} device_us={} pipeline_us={} first_target_us={} primitive_render_map_us={} primitive_contract_readback_us={} hybrid_upload_frame_us={} hybrid_cache_hit_frame_us={} cpu_comparison_us={} proof_us={} final_render_map_us={} final_contract_readback_us={} threads={} fds={} rss_kib={} stats={:?} cache={:?}",
            renderer.info.name,
            renderer.info.backend,
            renderer.info.device_type,
            renderer.info.driver,
            renderer.info.max_texture_dimension_2d,
            renderer.info.max_buffer_size,
            initialization_elapsed.as_micros(),
            renderer.info.adapter_selection_micros,
            renderer.info.device_creation_micros,
            renderer.info.pipeline_creation_micros,
            first_target_elapsed.as_micros(),
            primitive_render_elapsed.as_micros(),
            primitive_contract_readback_elapsed.as_micros(),
            hybrid_upload_elapsed.as_micros(),
            hybrid_cache_hit_elapsed.as_micros(),
            cpu_comparison_elapsed.as_micros(),
            rendering_started.elapsed().as_micros(),
            final_render_elapsed.as_micros(),
            final_readback_elapsed.as_micros(),
            observed_threads,
            observed_file_descriptors,
            observed_rss_kib,
            renderer.statistics(),
            renderer.cache_usage(),
        );
    }

    fn render_gpu_frame(
        renderer: &mut VelloOffscreenRenderer,
        frame: &crate::LiveGpuPreparedFrame,
    ) -> Vec<u8> {
        render_prepared_frame(renderer, frame.prepared())
    }

    fn render_prepared_frame(
        renderer: &mut VelloOffscreenRenderer,
        frame: &crate::render::PreparedRender,
    ) -> Vec<u8> {
        let plan = &frame.plan;
        let target = RenderTarget {
            width: plan.physical_width,
            height: plan.physical_height,
            pixel_format: PixelFormat::PremultipliedRgba8,
        };
        if !renderer.targets.contains_key(&plan.surface) {
            renderer.create_target(plan.surface, target).unwrap();
        }
        renderer
            .prepare(
                plan,
                GpuPreparedScene::from_cpu(
                    plan.document,
                    frame.prepared.clone(),
                    plan.scene.live_resources(),
                    collect_effect_plans(&plan.scene),
                ),
            )
            .unwrap();
        let result = renderer.render(plan, target).unwrap();
        renderer.readback(result).unwrap()
    }

    mod examples;
    mod execution;
    mod standalone_images;
    mod standalone_widgets;

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_component_state_repaint_retains_package_graph_images() {
        let manifest =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/package-graph/shell.json");
        let snapshot = PackageSnapshotLoader::new()
            .load_manifest(manifest)
            .unwrap();
        let panel = snapshot
            .root_manifest()
            .unwrap()
            .surfaces
            .iter()
            .find(|surface| surface.id() == "panel")
            .unwrap();
        let mut live = LiveDocument::load_surface_snapshot(
            Arc::clone(&snapshot),
            panel,
            LiveDocumentKind::Panel,
            3440,
            52,
        )
        .unwrap();
        let request = crate::LiveRenderRequest::new(3440, 52, 120).unwrap();
        let mut gpu = VelloOffscreenRenderer::new(false).unwrap();
        let mut cpu = CpuRenderSession::default();

        live.apply_bound_text(&[(StateBindingKey::ClockTime, "10:01".to_owned())])
            .unwrap();
        let initial = live
            .prepare_gpu_pending_for(request, 91, 1)
            .unwrap()
            .unwrap();
        let initial_expected = cpu.render_prepared_cpu(initial.prepared()).unwrap().pixels;
        let initial_actual = render_gpu_frame(&mut gpu, &initial);
        let initial_difference = pixel_difference_metrics(&initial_expected, &initial_actual);
        let initial_resources: Vec<_> = initial
            .plan()
            .scene
            .live_resources()
            .into_iter()
            .filter(|(id, _)| matches!(id.kind, ResourceKind::RasterImage | ResourceKind::Svg))
            .collect();
        live.accept_gpu_frame(initial);

        for minute in 2..=6 {
            live.apply_bound_text(&[(StateBindingKey::ClockTime, format!("10:{minute:02}"))])
                .unwrap();
            let updated = live
                .prepare_gpu_pending_for(request, 91, 1)
                .unwrap()
                .unwrap();
            let updated_expected = cpu.render_prepared_cpu(updated.prepared()).unwrap().pixels;
            let updated_actual = render_gpu_frame(&mut gpu, &updated);
            let updated_difference = pixel_difference_metrics(&updated_expected, &updated_actual);
            let updated_resources: Vec<_> = updated
                .plan()
                .scene
                .live_resources()
                .into_iter()
                .filter(|(id, _)| matches!(id.kind, ResourceKind::RasterImage | ResourceKind::Svg))
                .collect();
            assert_eq!(updated_resources, initial_resources);
            assert_tolerant_pixels(&updated_expected, &updated_actual, 4, 5.0);
            assert!(
                updated_difference.1 <= initial_difference.1 + 0.5,
                "frame {minute} CPU/Vello divergence grew from {:.3}% to {:.3}%",
                initial_difference.1,
                updated_difference.1
            );
            live.accept_gpu_frame(updated);
        }
        let statistics = gpu.statistics();
        assert!(statistics.gpu_effect_image_handle_creations > 0);
        assert!(statistics.gpu_effect_image_handle_reuses > 0);
        assert_eq!(statistics.gpu_effect_image_handle_replacements, 0);
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_native_color_filters_match_cpu_reference() {
        let filters = [
            ("brightness(0)", true),
            ("brightness(1)", false),
            ("brightness(8)", true),
            ("contrast(0)", true),
            ("contrast(1)", false),
            ("contrast(8)", true),
            ("grayscale(0)", false),
            ("grayscale(.5)", true),
            ("grayscale(1)", true),
            ("hue-rotate(0deg)", false),
            ("hue-rotate(90deg)", true),
            ("hue-rotate(-90deg)", true),
            ("invert(0)", false),
            ("invert(.5)", true),
            ("invert(1)", true),
            ("opacity(0)", true),
            ("opacity(.5)", true),
            ("opacity(1)", false),
            ("saturate(0)", true),
            ("saturate(1)", false),
            ("saturate(8)", true),
            ("sepia(0)", false),
            ("sepia(.5)", true),
            ("sepia(1)", true),
            ("brightness(2) contrast(2)", true),
            ("contrast(2) brightness(2)", true),
            ("grayscale(1) hue-rotate(90deg)", true),
            ("hue-rotate(90deg) grayscale(1)", true),
            ("invert(1) opacity(.5)", true),
            ("opacity(.5) invert(1)", true),
            ("brightness(8) brightness(.5)", true),
            ("brightness(.5) brightness(8)", true),
            ("sepia(1) saturate(8) contrast(2)", true),
            ("contrast(2) saturate(8) sepia(1)", true),
        ];
        let expected_passes =
            u64::try_from(filters.iter().filter(|(_, executes)| *executes).count()).unwrap();
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        for (index, (filter, _executes)) in filters.into_iter().enumerate() {
            let serial = 10_000 + index as u64;
            let (plan, prepared) = color_filter_document_proof(filter, None, serial, 120);
            let cpu_started = Instant::now();
            let expected = cpu_reference_pixels(&plan, prepared.clone());
            let cpu_micros = cpu_started.elapsed().as_micros();
            let gpu_started = Instant::now();
            let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
            let gpu_micros = gpu_started.elapsed().as_micros();
            assert_tolerant_pixels(&expected, &actual, 2, 2.0);
            let (maximum_error, differing_percent) = pixel_difference_metrics(&expected, &actual);
            eprintln!(
                "native_color_filter filter={filter} cpu_us={cpu_micros} gpu_offscreen_readback_us={gpu_micros} max_error={maximum_error} differing_percent={differing_percent:.3}"
            );
            renderer.release_target(plan.surface);
        }
        let statistics = renderer.statistics();
        assert_eq!(statistics.gpu_color_filter_passes, expected_passes);
        assert_eq!(statistics.gpu_color_filter_layer_creations, expected_passes);
        assert_eq!(
            statistics.gpu_color_filter_operation_uploads,
            statistics.gpu_color_filter_passes
        );
        assert_eq!(
            statistics.gpu_color_filter_cache_hits,
            expected_passes.saturating_sub(1)
        );
        assert_eq!(
            statistics.gpu_color_filter_identity_suppressions,
            u64::try_from(filters.len()).unwrap() - expected_passes
        );
        assert_eq!(statistics.fallback_requests, 0);
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_native_color_filter_includes_text_svg_and_box_shadow() {
        let (plan, prepared) = text_svg_document_proof(Some("sepia(.5) saturate(2)"), 60_001);
        let expected = cpu_reference_pixels(&plan, prepared.clone());
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
        assert_tolerant_pixels(&expected, &actual, 4, 3.0);
        assert_eq!(renderer.statistics().gpu_color_filter_passes, 1);
        assert_eq!(renderer.statistics().fallback_requests, 0);
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_native_blur_matches_cpu_algorithms_and_ordering() {
        let filters = [
            "blur(0)",
            "blur(.5px)",
            "blur(1px)",
            "blur(1.999px)",
            "blur(2px)",
            "blur(4px)",
            "blur(8px)",
            "blur(16px)",
            "blur(64px)",
            "brightness(2) blur(4px)",
            "blur(4px) brightness(2)",
            "opacity(.5) blur(4px)",
            "blur(4px) opacity(.5)",
            "grayscale(1) blur(2px) saturate(2)",
            "blur(1px) blur(4px)",
        ];
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        for (index, filter) in filters.into_iter().enumerate() {
            let (plan, prepared) =
                color_filter_document_proof(filter, None, 80_000 + index as u64, 120);
            let expected = cpu_reference_pixels(&plan, prepared.clone());
            let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
            let tolerance = if filter == "blur(0)" { 0 } else { 3 };
            assert_tolerant_pixels(&expected, &actual, tolerance, 0.0);
            let (maximum_error, differing_percent) = pixel_difference_metrics(&expected, &actual);
            eprintln!(
                "native_blur filter={filter} max_error={maximum_error} differing_percent={differing_percent:.3}"
            );
            renderer.release_target(plan.surface);
        }
        let statistics = renderer.statistics();
        assert!(statistics.gpu_blur_gaussian_passes > 0);
        assert!(statistics.gpu_blur_box_passes > 0);
        assert!(statistics.gpu_blur_premultiply_conversions > 0);
        assert!(statistics.gpu_blur_unpremultiply_conversions > 0);
        assert_eq!(statistics.fallback_requests, 0);
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_native_blur_preserves_fractional_scale_and_nesting() {
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        for numerator in [120, 150, 180] {
            let (plan, prepared) = color_filter_document_proof(
                "blur(1.5px) saturate(1.25)",
                Some("brightness(1.1) blur(.5px)"),
                81_000 + u64::from(numerator),
                numerator,
            );
            let expected = cpu_reference_pixels(&plan, prepared.clone());
            let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
            assert_tolerant_pixels(&expected, &actual, 4, 0.0);
            renderer.release_target(plan.surface);
        }
        let statistics = renderer.statistics();
        assert!(statistics.gpu_blur_gaussian_frames > 0);
        assert!(statistics.gpu_blur_three_box_frames > 0);
        assert_eq!(statistics.fallback_requests, 0);
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_native_blur_covers_text_svg_images_and_box_shadows() {
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        let (plan, prepared) = text_svg_document_proof(Some("blur(2px)"), 82_001);
        let expected = cpu_reference_pixels(&plan, prepared.clone());
        let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
        assert_tolerant_pixels(&expected, &actual, 4, 0.0);
        renderer.release_target(plan.surface);

        let surface = RenderSurfaceId {
            instance: 82_002,
            generation: 1,
        };
        let plan = proof_plan(surface, Some(modeled_blur_filter(2.0)));
        let recording = filtered_image_recording();
        let prepared = CpuPreparedScene {
            revision: plan.scene_revision,
            recording: recording.clone(),
        };
        let expected = cpu_reference_pixels(&plan, prepared);
        let actual = gpu_pixels(&mut renderer, &plan, recording);
        assert_tolerant_pixels(&expected, &actual, 4, 0.0);
        assert!(actual.as_chunks::<4>().0.iter().all(|pixel| {
            pixel[0] <= pixel[3]
                && pixel[1] <= pixel[3]
                && pixel[2] <= pixel[3]
                && (pixel[3] != 0 || pixel[..3] == [0, 0, 0])
        }));
        assert_eq!(renderer.statistics().fallback_requests, 0);
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_native_color_filter_reuse_stress_is_bounded() {
        const FRAMES: u64 = 500;
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        for index in 0..FRAMES {
            let factor = 1.1 + (index % 8) as f32 * 0.1;
            let filter = format!("brightness({factor:.1}) contrast(1.2)");
            let (plan, prepared) = color_filter_document_proof(&filter, None, 70_000 + index, 120);
            let expected =
                (index % 100 == 0).then(|| cpu_reference_pixels(&plan, prepared.clone()));
            let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
            if let Some(expected) = expected {
                assert_tolerant_pixels(&expected, &actual, 2, 2.0);
            }
            renderer.release_target(plan.surface);
        }
        let statistics = renderer.statistics();
        assert_eq!(statistics.gpu_color_filter_passes, FRAMES);
        assert_eq!(statistics.gpu_color_filter_layer_creations, FRAMES);
        assert_eq!(statistics.gpu_color_filter_operation_uploads, FRAMES);
        assert_eq!(
            statistics.gpu_color_filter_cache_hits,
            FRAMES.saturating_sub(1)
        );
        assert_eq!(statistics.fallback_requests, 0);
        assert!(renderer.targets.is_empty());
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_native_blur_reuse_stress_is_bounded() {
        const FRAMES: u64 = 500;
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        for index in 0..FRAMES {
            let sigma = if index.is_multiple_of(2) { 0.5 } else { 4.0 };
            let filter = format!("brightness(1.1) blur({sigma:.1}px)");
            let (plan, prepared) = color_filter_document_proof(&filter, None, 90_000 + index, 120);
            let expected =
                (index % 100 == 0).then(|| cpu_reference_pixels(&plan, prepared.clone()));
            let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
            if let Some(expected) = expected {
                assert_tolerant_pixels(&expected, &actual, 3, 0.0);
            }
            renderer.release_target(plan.surface);
        }
        let statistics = renderer.statistics();
        assert_eq!(
            statistics
                .gpu_blur_gaussian_frames
                .saturating_add(statistics.gpu_blur_three_box_frames),
            FRAMES
        );
        assert_eq!(statistics.gpu_blur_gaussian_passes, FRAMES);
        assert_eq!(statistics.gpu_blur_box_passes, (FRAMES / 2) * 6);
        assert_eq!(statistics.gpu_blur_kernel_uploads, 1);
        assert_eq!(statistics.gpu_blur_kernel_cache_hits, FRAMES / 2 - 1);
        assert_eq!(statistics.gpu_blur_box_parameter_uploads, (FRAMES / 2) * 6);
        assert_eq!(statistics.gpu_blur_layer_creations, FRAMES);
        assert_eq!(statistics.gpu_blur_layer_reuses, 0);
        assert_eq!(statistics.gpu_blur_pipeline_failures, 0);
        assert_eq!(statistics.gpu_blur_allocation_failures, 0);
        assert_eq!(statistics.fallback_requests, 0);
        assert!(renderer.targets.is_empty());
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_native_color_filters_preserve_fractional_scale() {
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        for numerator in [120, 150, 180] {
            let serial = 20_000 + u64::from(numerator);
            let (plan, prepared) =
                color_filter_document_proof("invert(.5) saturate(2)", None, serial, numerator);
            let expected = cpu_reference_pixels(&plan, prepared.clone());
            let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
            assert_tolerant_pixels(&expected, &actual, 4, 3.0);
            renderer.release_target(plan.surface);
        }
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_nested_native_color_filters_execute_inside_out() {
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        let (plan, prepared) =
            color_filter_document_proof("invert(1)", Some("brightness(.5)"), 30_001, 120);
        let expected = cpu_reference_pixels(&plan, prepared.clone());
        let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
        assert_tolerant_pixels(&expected, &actual, 2, 2.0);
        let statistics = renderer.statistics();
        assert_eq!(statistics.gpu_color_filter_passes, 2);
        assert_eq!(statistics.gpu_color_filter_layer_creations, 2);
        assert_eq!(statistics.fallback_requests, 0);
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_identity_color_list_suppresses_layer_pipeline_and_upload() {
        let (plan, prepared) = color_filter_document_proof(
            "brightness(1) contrast(1) grayscale(0) hue-rotate(0deg) invert(0) opacity(1) saturate(1) sepia(0)",
            None,
            40_002,
            120,
        );
        let expected = cpu_reference_pixels(&plan, prepared.clone());
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
        assert_tolerant_pixels(&expected, &actual, 2, 1.0);
        let statistics = renderer.statistics();
        assert_eq!(statistics.gpu_color_filter_identity_suppressions, 1);
        assert_eq!(statistics.gpu_color_filter_layer_creations, 0);
        assert_eq!(statistics.gpu_color_filter_passes, 0);
        assert_eq!(statistics.gpu_color_filter_operation_uploads, 0);
        assert!(renderer.color_effect_pipeline.is_none());
        assert!(renderer.blur_effect_pipelines.is_none());
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_identity_blur_suppresses_layer_pipeline_and_parameters() {
        let (plan, prepared) = color_filter_document_proof("blur(0)", None, 40_003, 120);
        let expected = cpu_reference_pixels(&plan, prepared.clone());
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
        assert_eq!(actual, expected);
        let statistics = renderer.statistics();
        assert_eq!(statistics.gpu_color_filter_identity_suppressions, 1);
        assert_eq!(statistics.gpu_blur_layer_creations, 0);
        assert_eq!(statistics.gpu_blur_gaussian_passes, 0);
        assert_eq!(statistics.gpu_blur_box_passes, 0);
        assert_eq!(statistics.gpu_blur_kernel_uploads, 0);
        assert!(renderer.blur_effect_pipelines.is_none());
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_transparent_drop_shadow_suppresses_shadow_resources() {
        let (plan, prepared) =
            color_filter_document_proof("drop-shadow(8px 4px 2px transparent)", None, 40_004, 120);
        let expected = cpu_reference_pixels(&plan, prepared.clone());
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
        assert_eq!(actual, expected);
        let statistics = renderer.statistics();
        assert_eq!(statistics.gpu_shadow_layer_creations, 0);
        assert_eq!(statistics.gpu_shadow_mask_allocations, 0);
        assert_eq!(statistics.gpu_shadow_composition_passes, 0);
        assert_eq!(statistics.gpu_shadow_parameter_uploads, 0);
        assert!(renderer.shadow_effect_pipelines.is_none());
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_native_drop_shadow_matches_cpu_blur_offset_color_and_ordering() {
        let filters = [
            "drop-shadow(0 0 black)",
            "drop-shadow(4px 4px black)",
            "drop-shadow(-4px 4px black)",
            "drop-shadow(4px -4px black)",
            "drop-shadow(.5px .5px 0 black)",
            "drop-shadow(0 0 .5px black)",
            "drop-shadow(0 0 1px black)",
            "drop-shadow(0 0 2px black)",
            "drop-shadow(0 0 4px black)",
            "drop-shadow(0 0 16px black)",
            "drop-shadow(0 0 64px black)",
            "drop-shadow(4px 4px 4px rgb(255 0 0 / 50%))",
            "drop-shadow(4px 4px currentColor)",
            "opacity(.5) drop-shadow(4px 4px 4px black)",
            "drop-shadow(4px 4px 4px black) opacity(.5)",
            "blur(4px) drop-shadow(8px 0 2px red)",
            "drop-shadow(8px 0 2px red) blur(4px)",
            "grayscale(1) drop-shadow(0 4px 4px currentColor)",
            "drop-shadow(0 4px 4px currentColor) grayscale(1)",
            "brightness(2) drop-shadow(4px 4px black) blur(2px) contrast(2)",
        ];
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        for (index, filter) in filters.into_iter().enumerate() {
            let (plan, prepared) =
                color_filter_document_proof(filter, None, 50_000 + index as u64, 120);
            let cpu_started = Instant::now();
            let expected = cpu_reference_pixels(&plan, prepared.clone());
            let cpu_elapsed = cpu_started.elapsed();
            let gpu_started = Instant::now();
            let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
            let gpu_elapsed = gpu_started.elapsed();
            let tolerance = if filter.contains(".5px .5px")
                || filter == "brightness(2) drop-shadow(4px 4px black) blur(2px) contrast(2)"
            {
                4
            } else {
                3
            };
            assert_tolerant_pixels(&expected, &actual, tolerance, 0.0);
            let (maximum_error, differing_percent) = pixel_difference_metrics(&expected, &actual);
            eprintln!(
                "native_drop_shadow filter={filter} cpu_us={} gpu_offscreen_readback_us={} max_error={maximum_error} differing_percent={differing_percent:.3}",
                cpu_elapsed.as_micros(),
                gpu_elapsed.as_micros(),
            );
            renderer.release_target(plan.surface);
        }
        let statistics = renderer.statistics();
        assert_eq!(
            statistics.gpu_shadow_composition_passes,
            u64::try_from(filters.len()).unwrap()
        );
        assert_eq!(
            statistics.gpu_shadow_mask_extractions,
            statistics.gpu_shadow_composition_passes
        );
        assert!(statistics.gpu_shadow_mask_blur_passes > 0);
        assert!(statistics.gpu_shadow_fractional_offset_samples > 0);
        assert!(statistics.gpu_shadow_parameter_uploads > 0);
        assert_eq!(statistics.gpu_shadow_cpu_fallbacks, 0);
        assert_eq!(statistics.fallback_requests, 0);
        eprintln!(
            "native_drop_shadow_stats layers={} masks={} mask_blur_passes={} compositions={} output_pixels={}",
            statistics.gpu_shadow_layer_creations,
            statistics.gpu_shadow_mask_allocations,
            statistics.gpu_shadow_mask_blur_passes,
            statistics.gpu_shadow_composition_passes,
            statistics.gpu_shadow_output_pixels,
        );
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_native_drop_shadow_preserves_content_nesting_and_fractional_scale() {
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        for numerator in [120, 150, 180] {
            let (plan, prepared) = color_filter_document_proof(
                "drop-shadow(3.5px -1.5px 1.25px rgb(32 128 255 / 60%))",
                Some("blur(.5px) drop-shadow(-2.5px 1.5px .75px currentColor)"),
                51_000 + u64::from(numerator),
                numerator,
            );
            let expected = cpu_reference_pixels(&plan, prepared.clone());
            let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
            let (maximum_error, differing_percent) = pixel_difference_metrics(&expected, &actual);
            eprintln!(
                "native_nested_drop_shadow scale={numerator}/120 max_error={maximum_error} differing_percent={differing_percent:.3}"
            );
            assert_tolerant_pixels(&expected, &actual, 4, 0.0);
            assert!(!renderer.effect_image_cache.frame_bindings.is_empty());
            renderer.release_target(plan.surface);
        }

        let (baseline_plan, baseline_prepared) = text_svg_document_proof(None, 51_499);
        let baseline_expected = cpu_reference_pixels(&baseline_plan, baseline_prepared.clone());
        let baseline_actual =
            gpu_pixels(&mut renderer, &baseline_plan, baseline_prepared.recording);
        assert!(renderer.effect_image_cache.frame_bindings.is_empty());
        let (baseline_error, baseline_differing) =
            pixel_difference_metrics(&baseline_expected, &baseline_actual);
        eprintln!(
            "native_content_baseline max_error={baseline_error} differing_percent={baseline_differing:.3}"
        );
        renderer.release_target(baseline_plan.surface);

        let (plan, prepared) =
            text_svg_document_proof(Some("drop-shadow(4px 3px 2px #20408080)"), 51_500);
        let expected = cpu_reference_pixels(&plan, prepared.clone());
        let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
        assert_eq!(renderer.effect_image_cache.frame_bindings.len(), 1);
        let (shadow_error, shadow_differing) = pixel_difference_metrics(&expected, &actual);
        eprintln!(
            "native_content_shadow max_error={shadow_error} differing_percent={shadow_differing:.3}"
        );
        assert!(
            shadow_error <= baseline_error,
            "drop shadow increased the established CPU/Vello content-rasterization maximum from {baseline_error} to {shadow_error}"
        );
        assert!(
            shadow_differing <= baseline_differing + 5.0,
            "drop shadow increased CPU/Vello content-rasterization divergence by more than five percentage points"
        );
        assert!(renderer.statistics().gpu_shadow_layer_creations >= 7);
        assert_eq!(renderer.statistics().gpu_shadow_cpu_fallbacks, 0);
    }

    #[test]
    #[ignore = "requires a compatible Vulkan or GLES adapter"]
    fn hardware_native_drop_shadow_replacement_stress_remains_bounded() {
        let mut renderer =
            VelloOffscreenRenderer::new(false).expect("compatible offscreen GPU adapter");
        for index in 0..500u64 {
            let sigma = match index % 4 {
                0 => ".5",
                1 => "1",
                2 => "2",
                _ => "4",
            };
            let direction = if index % 2 == 0 { "" } else { "-" };
            let filter = format!(
                "brightness(1.1) drop-shadow({direction}{}.5px 1.5px {sigma}px rgb(32 96 192 / 60%)) blur(.5px)",
                index % 9
            );
            let (plan, prepared) = color_filter_document_proof(&filter, None, 52_000 + index, 120);
            let expected =
                (index % 100 == 0).then(|| cpu_reference_pixels(&plan, prepared.clone()));
            let actual = gpu_pixels(&mut renderer, &plan, prepared.recording);
            if let Some(expected) = expected {
                assert_tolerant_pixels(&expected, &actual, 4, 0.0);
            }
            renderer.release_target(plan.surface);
        }
        let statistics = renderer.statistics();
        assert_eq!(statistics.gpu_shadow_composition_passes, 500);
        assert_eq!(statistics.gpu_shadow_cpu_fallbacks, 0);
        assert_eq!(statistics.fallback_requests, 0);
        assert!(statistics.gpu_shadow_cache_hits >= 499);
        assert!(statistics.gpu_blur_kernel_cache_hits > 0);
        assert!(renderer.targets.is_empty());
    }
}
