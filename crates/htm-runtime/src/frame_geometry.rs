//! Shared admission boundary for physical frames and portable CPU fallback.

use crate::RuntimeError;

pub(crate) const MAX_LOGICAL_DIMENSION: u32 = 16_384;
// The locked CPU image renderer uses u16 coordinates. Its vello_common coarse
// rasterizer clamps the exclusive wide-tile end to u16::MAX / 256, so the last
// complete 256px column ends at 65,280. Its rectangle path rounds exclusive
// vertical coverage to complete 4px tiles. Keep both paths representable,
// including on GPU targets that can require portable CPU fallback.
pub(crate) const MAX_PHYSICAL_WIDTH: u32 = (u16::MAX as u32 / 256) * 256;
pub(crate) const MAX_PHYSICAL_HEIGHT: u32 = (u16::MAX as u32 / 4) * 4;
pub(crate) const MAX_FRAME_BYTES: usize = 256 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PhysicalFrameSize {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) byte_len: usize,
}

impl PhysicalFrameSize {
    pub(crate) fn new(width: u32, height: u32) -> Result<Self, RuntimeError> {
        if width == 0 || height == 0 {
            return Err(RuntimeError::InvalidPackage(
                "physical frame dimensions must be nonzero".into(),
            ));
        }
        if width > MAX_PHYSICAL_WIDTH || height > MAX_PHYSICAL_HEIGHT {
            return Err(RuntimeError::LimitExceeded(format!(
                "physical frame {width}x{height} exceeds the portable limit {MAX_PHYSICAL_WIDTH}x{MAX_PHYSICAL_HEIGHT}"
            )));
        }
        let byte_len = u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|pixels| pixels.checked_mul(4))
            .and_then(|bytes| usize::try_from(bytes).ok())
            .ok_or_else(|| {
                RuntimeError::LimitExceeded("physical frame byte count overflow".into())
            })?;
        if byte_len > MAX_FRAME_BYTES {
            return Err(RuntimeError::LimitExceeded(format!(
                "physical frame requires {byte_len} bytes; limit is {MAX_FRAME_BYTES}"
            )));
        }
        Ok(Self {
            width,
            height,
            byte_len,
        })
    }

    /// Preserve headless nearest-pixel sizing, but validate before narrowing.
    pub(crate) fn rounded(
        logical_width: u32,
        logical_height: u32,
        scale: f64,
    ) -> Result<Self, RuntimeError> {
        validate_logical_dimensions(logical_width, logical_height)?;
        if !scale.is_finite() || scale <= 0.0 {
            return Err(RuntimeError::InvalidPackage(
                "viewport scale must be positive and finite".into(),
            ));
        }
        let dimension = |logical, limit| {
            let scaled = (f64::from(logical) * scale).round();
            if !scaled.is_finite() || scaled > f64::from(limit) {
                return Err(RuntimeError::LimitExceeded(
                    "scaled frame exceeds the portable physical dimension limit".into(),
                ));
            }
            if scaled < 1.0 {
                return Err(RuntimeError::InvalidPackage(
                    "viewport scale rounds a physical dimension to zero".into(),
                ));
            }
            Ok(scaled as u32)
        };
        Self::new(
            dimension(logical_width, MAX_PHYSICAL_WIDTH)?,
            dimension(logical_height, MAX_PHYSICAL_HEIGHT)?,
        )
    }
}

pub(crate) fn validate_logical_dimensions(width: u32, height: u32) -> Result<(), RuntimeError> {
    if width == 0 || height == 0 {
        return Err(RuntimeError::InvalidPackage(
            "viewport dimensions must be nonzero".into(),
        ));
    }
    if width > MAX_LOGICAL_DIMENSION || height > MAX_LOGICAL_DIMENSION {
        return Err(RuntimeError::LimitExceeded(format!(
            "viewport {width}x{height} exceeds {MAX_LOGICAL_DIMENSION}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_physical_dimensions_and_byte_budget_are_checked_before_narrowing() {
        assert_eq!(PhysicalFrameSize::new(65_280, 1).unwrap().byte_len, 261_120);
        assert!(PhysicalFrameSize::new(1, 65_532).is_ok());
        assert!(PhysicalFrameSize::new(65_281, 1).is_err());
        assert!(PhysicalFrameSize::new(1, 65_533).is_err());
        assert!(PhysicalFrameSize::new(65_535, 1).is_err());
        assert!(PhysicalFrameSize::new(65_536, 1).is_err());
        assert!(PhysicalFrameSize::new(1, 65_536).is_err());
        assert!(PhysicalFrameSize::new(0, 1).is_err());
        assert!(PhysicalFrameSize::new(u32::MAX, u32::MAX).is_err());
        assert_eq!(
            PhysicalFrameSize::new(8_192, 8_192).unwrap().byte_len,
            MAX_FRAME_BYTES
        );
        assert!(PhysicalFrameSize::new(8_193, 8_193).is_err());
    }

    #[test]
    fn rounded_headless_geometry_rejects_zero_overflow_and_nonfinite_results() {
        assert_eq!(
            PhysicalFrameSize::rounded(1_000, 1, 65.28).unwrap().width,
            65_280
        );
        for (width, height, scale) in [
            (16_384, 1, 4.0),
            (1, 16_384, 4.0),
            (1, 1, 0.1),
            (1, 1, f64::MAX),
            (1, 1, f64::NAN),
            (1, 1, f64::INFINITY),
            (1, 1, 0.0),
            (u32::MAX, 1, 1.0),
        ] {
            assert!(PhysicalFrameSize::rounded(width, height, scale).is_err());
        }
    }
}
