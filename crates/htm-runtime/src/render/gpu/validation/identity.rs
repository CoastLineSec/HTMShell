//! Strict physical validation uses only the identity WGPU actually exposes.
//! A model match does not establish a particular board's PCI address.

use super::wgpu;
use serde_json::{Value, json};

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Filter {
    pub(super) name: Option<String>,
    pub(super) vendor: Option<u32>,
    pub(super) device: Option<u32>,
    pub(super) pci: Option<String>,
}

impl Filter {
    pub(super) fn is_empty(&self) -> bool {
        self.name.is_none() && self.vendor.is_none() && self.device.is_none() && self.pci.is_none()
    }
}

// WGPU Vulkan emits lowercase dddd:bb:ss.f. Reject partial addresses, including
// a missing domain, and out-of-range PCI slot/function numbers.
fn valid_pci(pci: &str) -> bool {
    pci.len() == 12
        && pci.bytes().enumerate().all(|(index, byte)| match index {
            4 | 7 => byte == b':',
            8 => matches!(byte, b'0' | b'1'),
            10 => byte == b'.',
            11 => matches!(byte, b'0'..=b'7'),
            _ => matches!(byte, b'0'..=b'9' | b'a'..=b'f'),
        })
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && !name.contains(char::is_control)
        && name != "?"
        && !name.eq_ignore_ascii_case("unknown")
}

pub(super) fn validate(filter: &Filter) -> Result<(), String> {
    if filter.name.as_deref().is_some_and(|name| !valid_name(name)) {
        return Err("expected a complete, nonblank adapter name".into());
    }
    if filter.pci.as_deref().is_some_and(|pci| !valid_pci(pci)) {
        return Err("expected a lowercase PCI address (dddd:bb:ss.f)".into());
    }
    if filter.vendor == Some(0) || filter.device == Some(0) {
        return Err("zero is not an identifiable vendor or device ID".into());
    }
    if filter.name.is_none()
        && filter.pci.is_none()
        && filter.vendor.is_some() != filter.device.is_some()
    {
        return Err("specify both vendor and device IDs, an exact name, or a PCI address".into());
    }
    Ok(())
}

pub(super) fn assess(info: &wgpu::AdapterInfo, filter: &Filter) -> Result<Value, String> {
    use wgpu::DeviceType::{DiscreteGpu, IntegratedGpu};

    validate(filter)?;
    if !matches!(info.device_type, IntegratedGpu | DiscreteGpu) {
        return Err(format!("not a physical GPU class: {:?}", info.device_type));
    }
    if !valid_name(&info.name) || info.vendor == 0 {
        return Err("missing renderer name or vendor".into());
    }
    // The pinned GL backend infers class from strings and can classify Intel
    // before testing for a software renderer. Check contradictory evidence too.
    let description =
        format!("{} {} {}", info.name, info.driver, info.driver_info).to_ascii_lowercase();
    if [
        "llvmpipe",
        "lavapipe",
        "softpipe",
        "swiftshader",
        "swrast",
        "software rasterizer",
        "software renderer",
        "mesa offscreen",
        "microsoft basic render",
        "virgl",
        "virtio",
        "svga3d",
    ]
    .into_iter()
    .any(|marker| description.contains(marker))
    {
        return Err("software or virtual renderer reported".into());
    }
    // GL exposes no numeric device ID in this pin. A Mesa-generic vendor ID
    // alone (also used by llvmpipe) cannot corroborate that renderer's model.
    if info.device == 0 && (info.backend != wgpu::Backend::Gl || info.vendor == 0x10005) {
        return Err("insufficient hardware identity without a device ID".into());
    }
    let pci = info.device_pci_bus_id.as_str();
    if !pci.is_empty() && !valid_pci(pci) {
        return Err("malformed adapter PCI address".into());
    }
    if filter.name.as_ref().is_some_and(|name| name != &info.name) {
        return Err("exact adapter name mismatch".into());
    }
    if filter.vendor.is_some_and(|vendor| vendor != info.vendor) {
        return Err("adapter vendor ID mismatch".into());
    }
    if filter.device.is_some_and(|device| device != info.device) {
        return Err("adapter device ID missing or mismatched".into());
    }
    if filter
        .pci
        .as_deref()
        .is_some_and(|expected| expected != pci)
    {
        return Err("adapter PCI address missing or mismatched".into());
    }
    Ok(json!({
        "basis": if pci.is_empty() { "wgpu-model" } else { "wgpu-pci" },
        "name": info.name,
        "vendor": info.vendor,
        "device": (info.device != 0).then_some(info.device),
        "pci": (!pci.is_empty()).then_some(pci),
    }))
}

pub(super) fn modeled_vulkan() -> wgpu::AdapterInfo {
    wgpu::AdapterInfo {
        name: "Example GPU".into(),
        vendor: 0x1234,
        device: 0x5678,
        device_type: wgpu::DeviceType::DiscreteGpu,
        device_pci_bus_id: "0000:03:00.0".into(),
        driver: "Example".into(),
        driver_info: String::new(),
        backend: wgpu::Backend::Vulkan,
        subgroup_min_size: 8,
        subgroup_max_size: 32,
        transient_saves_memory: Some(false),
        limit_bucket: None,
    }
}

#[test]
fn invalid_or_incomplete_identifiers_fail_closed() {
    assert!(validate(&Filter::default()).is_ok());
    for address in [
        "",
        "03:00.0",
        "0000:03:20.0",
        "0000:03:00.8",
        "0000:FB:00.0",
        "0000:03:00.0!",
    ] {
        let filter = Filter {
            pci: Some(address.into()),
            ..Filter::default()
        };
        assert!(validate(&filter).is_err(), "{address:?}");
    }
    assert!(valid_pci("ffff:ff:1f.7"));
    for name in ["", " ", " GPU", "GPU\n", "?", "unknown"] {
        let filter = Filter {
            name: Some(name.into()),
            ..Filter::default()
        };
        assert!(validate(&filter).is_err(), "{name:?}");
    }
    for (vendor, device) in [
        (Some(1), None),
        (None, Some(2)),
        (Some(0), Some(2)),
        (Some(1), Some(0)),
    ] {
        let filter = Filter {
            vendor,
            device,
            ..Filter::default()
        };
        assert!(validate(&filter).is_err(), "{filter:?}");
    }
}

#[test]
fn physical_match_requires_every_requested_field_exactly() {
    let info = modeled_vulkan();
    let filter = Filter {
        name: Some(info.name.clone()),
        vendor: Some(info.vendor),
        device: Some(info.device),
        pci: Some(info.device_pci_bus_id.clone()),
    };
    assert_eq!(assess(&info, &filter).unwrap()["basis"], "wgpu-pci");
    let mismatches: [fn(&mut Filter); 5] = [
        |f| f.name = Some("Example".into()),
        |f| f.name = Some("example gpu".into()),
        |f| f.vendor = Some(0x1235),
        |f| f.device = Some(0x5679),
        |f| f.pci = Some("0001:03:00.0".into()),
    ];
    for change in mismatches {
        let mut wrong = filter.clone();
        change(&mut wrong);
        assert!(assess(&info, &wrong).is_err(), "{wrong:?}");
    }
}

#[test]
fn gl_model_does_not_imply_a_device_id_or_pci_address() {
    let mut gl = wgpu::AdapterInfo {
        backend: wgpu::Backend::Gl,
        device_type: wgpu::DeviceType::IntegratedGpu,
        device: 0,
        device_pci_bus_id: String::new(),
        ..modeled_vulkan()
    };
    let mut filter = Filter {
        name: Some(gl.name.clone()),
        ..Filter::default()
    };
    let identity = assess(&gl, &filter).unwrap();
    assert_eq!(identity["basis"], "wgpu-model");
    assert_eq!(identity["device"], Value::Null);
    assert_eq!(identity["pci"], Value::Null);
    filter.vendor = Some(gl.vendor);
    assert!(assess(&gl, &filter).is_ok());
    filter.device = Some(0x5678);
    assert!(assess(&gl, &filter).is_err());
    filter.device = None;
    filter.pci = Some("0000:03:00.0".into());
    assert!(assess(&gl, &filter).is_err());
    gl.vendor = 0x10005;
    assert!(assess(&gl, &Filter::default()).is_err());
}

#[test]
fn class_alone_or_contradictory_identity_is_not_physical_evidence() {
    use wgpu::DeviceType::{Cpu, Other, VirtualGpu};

    let contradictions: [fn(&mut wgpu::AdapterInfo); 10] = [
        |a| a.device_type = Cpu,
        |a| a.device_type = Other,
        |a| a.device_type = VirtualGpu,
        |a| a.name.clear(),
        |a| a.vendor = 0,
        |a| a.device = 0,
        |a| a.device_pci_bus_id = "03:00.0".into(),
        |a| a.name = "Intel LLVMpipe".into(),
        |a| a.driver = "SwiftShader".into(),
        |a| a.driver_info = "software rasterizer".into(),
    ];
    for change in contradictions {
        let mut adapter = modeled_vulkan();
        change(&mut adapter);
        assert!(assess(&adapter, &Filter::default()).is_err(), "{adapter:?}");
    }
}
