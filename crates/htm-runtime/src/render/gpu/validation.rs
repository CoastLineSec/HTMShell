//! Offscreen unit-test diagnostics only. The live presenter never reads these settings.
mod identity;

use super::{
    BackendError, BackendErrorKind, DeviceGeneration, VelloOffscreenRenderer, adapter_rank, wgpu,
};
use identity::Filter;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Auto,
    Vulkan,
    Gl,
    Software,
    Cpu,
    Fallback,
    List,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Request {
    mode: Mode,
    #[serde(flatten)]
    filter: Filter,
}

impl Request {
    fn parse(s: &str) -> Result<Self, String> {
        let request: Self = serde_json::from_str(s).map_err(|e| e.to_string())?;
        identity::validate(&request.filter)?;
        if !request.filter.is_empty() && !matches!(request.mode, Mode::Vulkan | Mode::Gl) {
            return Err("an adapter filter needs an explicit vulkan or gl backend".into());
        }
        Ok(request)
    }

    fn evidence(&self, a: &wgpu::AdapterInfo) -> Result<Value, String> {
        if (self.mode == Mode::Vulkan && a.backend != wgpu::Backend::Vulkan)
            || (self.mode == Mode::Gl && a.backend != wgpu::Backend::Gl)
            || !matches!(a.backend, wgpu::Backend::Vulkan | wgpu::Backend::Gl)
        {
            return Err("backend mismatch".into());
        }
        if self.mode == Mode::Software {
            return (a.device_type == wgpu::DeviceType::Cpu)
                .then(|| json!({"basis":"wgpu-cpu"}))
                .ok_or_else(|| "expected WGPU CPU adapter".into());
        }
        identity::assess(a, &self.filter)
    }
}

// No mutable process configuration. A test process has one immutable request,
// but each initialization (even within a single workload) gets its own ID.
#[derive(Default, Clone)]
pub(super) struct Trace(Option<Arc<Stream>>);

// The renderer and its fallback facade share one lifetime. The final
// receipt must follow *both* the last GPU map and any later CPU result.
struct Stream {
    id: u64,
    mode: Mode,
    records: AtomicU64,
}

impl Stream {
    fn emit(&self, mut fields: Value) {
        fields["id"] = self.id.into();
        fields["mode"] = json!(self.mode);
        fields["test"] = json!(std::thread::current().name());
        fields["process"] = std::process::id().into();
        fields["category"] = "offscreen".into();
        fields["sequence"] = self.records.fetch_add(1, Ordering::Relaxed).into();
        eprintln!("HTM_GPU {fields}");
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let records = self.records.load(Ordering::Relaxed);
        if records > 0 && self.mode != Mode::List {
            // Record zero is the initialization, including a failed attempt.
            self.emit(json!({"event": "finish", "executions": records - 1}));
        }
    }
}

impl Trace {
    /// Bind a diagnostic sidecar to the just-completed primary backing map.
    pub(super) fn last_record(&self) -> Option<(u64, u64)> {
        let stream = self.0.as_ref()?;
        Some((
            stream.id,
            stream.records.load(Ordering::Relaxed).checked_sub(1)?,
        ))
    }

    fn new(mode: Mode) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(Some(Arc::new(Stream {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            mode,
            records: AtomicU64::new(0),
        })))
    }

    fn emit(&self, generation: u64, mut fields: Value) {
        if let Some(stream) = &self.0 {
            fields["generation"] = generation.into();
            stream.emit(fields);
        }
    }

    pub(super) fn diagnostic_failure(
        &self,
        generation: DeviceGeneration,
        kind: &str,
        reason: &str,
    ) {
        self.emit(
            generation.0,
            json!({
                "event":"execution", "path":"physical", "status":"failed",
                "readback":kind, "fallback":false, "reason":reason,
            }),
        );
    }

    pub(super) fn mapped(&self, generation: DeviceGeneration, kind: &str) {
        if let Some(stream) = &self.0 {
            let path = if stream.mode == Mode::Software {
                "software"
            } else {
                "physical"
            };
            self.emit(
                generation.0,
                json!({
                    "event": "execution", "status": "ok", "path": path,
                    "readback": kind, "fallback": false
                }),
            );
        }
    }

    pub(super) fn reference(modeled: bool) -> Self {
        let Some(a) = configured() else {
            return Self::default();
        };
        let trace = a.trace;
        trace.emit(0,json!({"event":"init","status":if modeled{"modeled-unavailable"}else{"not-requested"},"request":a.request,"candidates":[],"selected":null}));
        trace
    }

    pub(super) fn cpu(&self, generation: u64, error: Option<BackendErrorKind>) {
        if let Some(stream) = &self.0 {
            let ok = cpu_expected(stream.mode, error);
            self.emit(generation,json!({"event":"execution","path":if error.is_some(){"cpu-fallback"}else{"cpu"},"status":if ok{"ok"}else{"failed"},"fallback":error.is_some(),"reason":error.map(|e|format!("{e:?}"))}));
        }
    }
}
fn cpu_expected(mode: Mode, error: Option<BackendErrorKind>) -> bool {
    matches!(
        (mode, error),
        (Mode::Cpu, None) | (Mode::Fallback, Some(BackendErrorKind::AdapterUnavailable))
    )
}

pub(super) struct Attempt {
    pub(super) trace: Trace,
    request: Request,
    candidates: Vec<Value>,
    matches: usize,
    selected: Option<wgpu::AdapterInfo>,
}

fn describe(a: &wgpu::AdapterInfo) -> Value {
    json!({"name":a.name,"vendor":(a.vendor!=0).then_some(a.vendor),"device":(a.device!=0).then_some(a.device),
        "pci":(!a.device_pci_bus_id.is_empty()).then_some(&a.device_pci_bus_id),
        "backend":format!("{:?}",a.backend),"device_type":format!("{:?}",a.device_type),
        "driver":a.driver,"driver_info":a.driver_info,"rank":adapter_rank(a)})
}

impl Attempt {
    fn new(request: Request) -> Self {
        Self {
            trace: Trace::new(request.mode),
            request,
            candidates: Vec::new(),
            matches: 0,
            selected: None,
        }
    }

    pub(super) fn inspect(&mut self, info: &wgpu::AdapterInfo, eligible: Result<(), &str>) -> bool {
        let evidence = self.request.evidence(info);
        if evidence.is_ok() {
            self.matches += 1;
        }
        // Automatic must validate the actual production winner. Do not remove
        // a software or unverified winner to manufacture a physical pass.
        let accepted = eligible.is_ok()
            && (matches!(self.request.mode, Mode::Auto | Mode::List) || evidence.is_ok());
        let mut row = describe(info);
        row["eligible"] = eligible.is_ok().into();
        row["accepted"] = accepted.into();
        row["rejection"] = json!(eligible.err().or_else(|| if accepted {
            None
        } else {
            evidence.as_ref().err().map(String::as_str)
        }));
        row["identity_error"] = json!(evidence.as_ref().err());
        row["evidence"] = json!(evidence.ok());
        self.candidates.push(row);
        accepted
    }

    pub(super) fn select(&mut self, first: Option<&wgpu::AdapterInfo>) -> Result<(), BackendError> {
        if !self.request.filter.is_empty() && self.matches > 1 {
            return Err(unavailable(
                "ambiguous physical adapter; supply a unique PCI address",
            ));
        }
        let Some(first) = first else {
            if self.matches > 0 {
                return Err(BackendError::new(
                    BackendErrorKind::UnsupportedCapability,
                    "matching adapter lacks required capabilities",
                    false,
                ));
            }
            return Err(unavailable(
                "no verified adapter matches; inspect candidate rejection reasons",
            ));
        };
        self.request.evidence(first).map_err(unavailable)?;
        self.selected = Some(first.clone());
        Ok(())
    }

    pub(super) fn verify(&self, actual: &wgpu::AdapterInfo) -> Result<(), BackendError> {
        if self.selected.as_ref() != Some(actual) {
            return Err(unavailable("adapter changed during initialization"));
        }
        Ok(())
    }

    fn report(&self, result: &Result<VelloOffscreenRenderer, BackendError>) {
        let status = match result {
            Ok(_) => "ready",
            Err(e) => match e.kind {
                BackendErrorKind::UnsupportedCapability => "unsupported",
                BackendErrorKind::AdapterUnavailable => "unavailable",
                _ => "initialization-failed",
            },
        };
        self.trace.emit(
            u64::from(result.is_ok()),
            json!({"event":"init","request":self.request,"candidates":self.candidates,
            "selected":self.selected.as_ref().map(describe),"status":status,
            "reason":result.as_ref().err().map(ToString::to_string)}),
        );
    }
}

fn unavailable(message: impl Into<String>) -> BackendError {
    BackendError::new(BackendErrorKind::AdapterUnavailable, message, false)
}

fn configured() -> Option<Attempt> {
    let raw = std::env::var_os("HTMSHELL_GPU_VALIDATION")?;
    let request=Request::parse(&raw.to_string_lossy()).unwrap_or_else(|e|{
        eprintln!("HTM_GPU {}",json!({"event":"configuration-error","status":"invalid","reason":e,"test":std::thread::current().name()}));
        panic!("invalid GPU validation request: {e}");
    });
    Some(Attempt::new(request))
}

pub(super) fn initialize(software: bool) -> (Result<VelloOffscreenRenderer, BackendError>, Trace) {
    let mut audit = configured();
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if let Some(a) = &audit {
        match a.request.mode {
            Mode::Vulkan => descriptor.backends = wgpu::Backends::VULKAN,
            Mode::Gl => descriptor.backends = wgpu::Backends::GL,
            Mode::Software | Mode::Auto => (),
            _ => panic!("not an offscreen renderer validation mode"),
        }
        assert_eq!(
            software,
            a.request.mode == Mode::Software,
            "workload and validation mode disagree"
        );
    }
    let result = VelloOffscreenRenderer::new_with_instance(
        wgpu::Instance::new(descriptor),
        software,
        None,
        audit.as_mut(),
    );
    if let Some(a) = &audit {
        a.report(&result);
    }
    (result, audit.map(|a| a.trace).unwrap_or_default())
}

mod tests;
