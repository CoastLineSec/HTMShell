mod contract;
mod cpu;
mod cpu_blur;
mod cpu_effects;
mod cpu_shadow;
mod damage;
mod effects;
mod frame;
#[cfg(feature = "gpu-renderer")]
mod gpu;
mod scene;

pub(crate) use cpu::CpuRenderSession;
#[cfg(feature = "gpu-renderer")]
pub(crate) use cpu::PreparedRender;
#[cfg(all(feature = "gpu-renderer", test))]
pub(crate) use gpu::{BackendInfo, render_prepared_for_test};
#[cfg(feature = "gpu-renderer")]
pub use gpu::{
    LiveGpuBackendInfo, LiveGpuConfiguration, LiveGpuError, LiveGpuErrorKind, LiveGpuPresenter,
    LiveGpuStatistics, LiveWaylandHandle, PendingLiveGpuFrame,
};
#[cfg(all(test, feature = "gpu-renderer"))]
pub(crate) use scene::build_retained_scene;
pub(crate) use scene::build_retained_scene_with_resources;

pub use contract::{
    BackendError, BackendErrorKind, PixelFormat, RenderResult, RenderTarget, Renderer,
};
#[cfg(feature = "gpu-renderer")]
pub use damage::PhysicalDamageRect;
pub use damage::{DamageRegion, logical_damage_to_physical};
#[cfg(all(test, feature = "gpu-renderer"))]
pub use effects::BlurEffect;
#[cfg(any(test, feature = "gpu-renderer"))]
pub use effects::ColorEffectKind;
#[cfg(test)]
pub use effects::{CanonicalF32, ColorEffect, EffectColor, ForegroundEffectColorSpace};
pub use effects::{
    DropShadowEffect, ForegroundEffect, ForegroundEffectCoverage, ForegroundEffectId,
    ForegroundEffectLayerMetadata, ForegroundEffectList, ForegroundEffectRejection,
    MAX_ACTIVE_FILTERED_ELEMENTS_PER_SURFACE, MAX_EFFECT_IMAGE_BYTES, MAX_EFFECT_LAYER_DIMENSION,
    MAX_EFFECT_SURFACE_BYTES, MAX_FILTER_DECLARATIONS_PER_DOCUMENT, MAX_FILTER_NESTING_DEPTH,
};
#[cfg(feature = "gpu-renderer")]
pub use effects::{MAX_EFFECT_PIPELINE_VARIANTS, MAX_FOREGROUND_EFFECT_FUNCTIONS};
pub use frame::{FramePlan, FrameReason, FrameReasonSet, RenderSurfaceId};
#[cfg(feature = "gpu-renderer")]
pub use scene::ResourceLifecycle;
#[cfg(test)]
pub use scene::SceneBounds;
#[cfg(all(test, feature = "gpu-renderer"))]
pub use scene::SceneResource;
#[cfg(test)]
pub use scene::{
    ResourceChange, ResourceOwner, SceneNode, SceneNodeChange, SceneNodeId, SceneResourceKey,
    SceneSubpart,
};
#[cfg(any(test, feature = "gpu-renderer"))]
pub use scene::{ResourceKind, SceneNodeKind};
pub use scene::{
    RetainedScene, SceneChangeKind, SceneDelta, SceneEffect, SceneResourceId, SceneResourceVersion,
    SceneRevision,
};

pub(crate) fn stable_hash_bytes(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    })
}

pub(crate) fn stable_hash_parts(parts: &[&str]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for part in parts {
        for byte in part.as_bytes().iter().chain(std::iter::once(&0xff)) {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
        }
    }
    hash
}
