use super::*;
use identity::modeled_vulkan;

#[test]
fn list_adapters() {
    let Some(mut audit) = configured() else {
        return;
    };
    assert_eq!(audit.request.mode, Mode::List);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    VelloOffscreenRenderer::adapters(&instance, false, None, Some(&mut audit)).unwrap();
    audit.trace.emit(
        0,
        json!({"event":"list","status":"ok","candidates":audit.candidates}),
    );
}

fn attempt(json: &str) -> Attempt {
    Attempt::new(Request::parse(json).unwrap())
}
fn pick(
    mut audit: Attempt,
    input: &[wgpu::AdapterInfo],
) -> Result<wgpu::AdapterInfo, BackendError> {
    let first = input
        .iter()
        .filter(|a| audit.inspect(a, Ok(())))
        .min_by_key(|a| adapter_rank(a));
    audit.select(first)?;
    let actual = first.unwrap();
    audit.verify(actual)?;
    Ok(actual.clone())
}

#[test]
fn explicit_lanes_do_not_change_automatic_order() {
    let vk = modeled_vulkan();
    let gl = wgpu::AdapterInfo {
        backend: wgpu::Backend::Gl,
        device_type: wgpu::DeviceType::IntegratedGpu,
        device: 0,
        device_pci_bus_id: String::new(),
        ..vk.clone()
    };
    let mut inventory = vec![vk.clone(), gl.clone()];
    assert_eq!(
        pick(attempt(r#"{"mode":"vulkan"}"#), &inventory).unwrap(),
        vk
    );
    assert_eq!(pick(attempt(r#"{"mode":"gl"}"#), &inventory).unwrap(), gl);
    assert_eq!(pick(attempt(r#"{"mode":"auto"}"#), &inventory).unwrap(), gl);
    let igpu = wgpu::AdapterInfo {
        device_type: wgpu::DeviceType::IntegratedGpu,
        ..vk
    };
    inventory.push(igpu.clone());
    assert_eq!(
        pick(attempt(r#"{"mode":"auto"}"#), &inventory).unwrap(),
        igpu
    );
}
#[test]
fn incorrect_modes_and_unsupported_backends_fail_closed() {
    for bad in [
        r#"{"mode":"bogus"}"#,
        r#"{"mode":"vulkan","node":7}"#,
        r#"{"mode":"software","name":"not a cpu"}"#,
    ] {
        assert!(Request::parse(bad).is_err());
    }
    let mut a = modeled_vulkan();
    a.backend = wgpu::Backend::Metal;
    assert!(pick(attempt(r#"{"mode":"auto"}"#), &[a]).is_err());
}

#[test]
fn same_model_requires_an_unambiguous_match_even_when_one_is_ineligible() {
    let a = modeled_vulkan();
    let b = wgpu::AdapterInfo {
        device_pci_bus_id: "0000:04:00.0".into(),
        ..a.clone()
    };
    let mut audit = attempt(r#"{"mode":"vulkan","name":"Example GPU"}"#);
    assert!(audit.inspect(&a, Ok(())));
    assert!(!audit.inspect(&b, Err("capability missing")));
    assert!(
        audit
            .select(Some(&a))
            .unwrap_err()
            .message
            .contains("ambiguous")
    );
    let devices = [a.clone(), b.clone()];
    assert_eq!(
        pick(
            attempt(r#"{"mode":"vulkan","pci":"0000:04:00.0"}"#),
            &devices
        )
        .unwrap(),
        b
    );
    assert!(
        pick(
            attempt(r#"{"mode":"vulkan","device":123,"vendor":42}"#),
            &devices
        )
        .is_err()
    );
    let mut proof = attempt(r#"{"mode":"auto"}"#);
    proof.select(Some(&a)).unwrap();
    assert!(proof.verify(&b).is_err());
}

#[test]
fn software_requires_its_own_lane() {
    let gpu = modeled_vulkan();
    let sw = wgpu::AdapterInfo {
        device_type: wgpu::DeviceType::Cpu,
        name: "llvmpipe".into(),
        ..gpu.clone()
    };
    let devices = [gpu, sw.clone()];
    assert_eq!(
        pick(attempt(r#"{"mode":"software"}"#), &devices).unwrap(),
        sw
    );
    for mode in [Mode::Auto, Mode::Vulkan, Mode::Gl] {
        assert!(
            pick(
                Attempt::new(Request {
                    mode,
                    filter: Filter::default()
                }),
                &devices[1..]
            )
            .is_err()
        );
    }
}

#[test]
fn successful_offscreen_filter_does_not_prove_surface_support() {
    use super::super::adapter_eligibility;
    use wgpu::TextureUsages;
    let a = modeled_vulkan();
    let all = TextureUsages::all();
    assert!(adapter_eligibility(&a, all, false, || None).is_ok());
    let missing = adapter_eligibility(&a, all - TextureUsages::COPY_SRC, false, || None);
    let mut audit = attempt(r#"{"mode":"vulkan"}"#);
    assert!(!audit.inspect(&a, missing));
    assert_eq!(
        audit.select(None).unwrap_err().kind,
        BackendErrorKind::UnsupportedCapability
    );
    let opaque = wgpu::SurfaceCapabilities {
        formats: vec![wgpu::TextureFormat::Bgra8Unorm],
        present_modes: vec![wgpu::PresentMode::Fifo],
        alpha_modes: vec![wgpu::CompositeAlphaMode::Opaque],
        ..Default::default()
    };
    assert!(
        adapter_eligibility(&a, all, false, || Some(opaque))
            .unwrap_err()
            .contains("alpha")
    );
}

#[test]
fn per_instance_ids_do_not_alias_and_fallback_is_never_physical() {
    let first = Trace::new(Mode::Auto);
    let second = Trace::new(Mode::Auto);
    assert_ne!(first.0.unwrap().id, second.0.unwrap().id);
    for kind in [
        BackendErrorKind::TargetAllocation,
        BackendErrorKind::BackendReset,
        BackendErrorKind::Readback,
        BackendErrorKind::Render,
        BackendErrorKind::AdapterUnavailable,
    ] {
        for lane in [Mode::Auto, Mode::Vulkan, Mode::Gl, Mode::Software] {
            assert!(!cpu_expected(lane, Some(kind)));
        }
    }
    assert!(cpu_expected(
        Mode::Fallback,
        Some(BackendErrorKind::AdapterUnavailable)
    ));
    assert!(!cpu_expected(
        Mode::Fallback,
        Some(BackendErrorKind::Render)
    ));
    assert!(cpu_expected(Mode::Cpu, None));
}
