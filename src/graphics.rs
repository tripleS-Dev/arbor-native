//! Windows must not load vendor Vulkan drivers, even during adapter discovery.
use anyhow::{Result, bail};
use eframe::egui_wgpu::WgpuSetupExisting;
use wgpu::{Backends, DeviceType, Instance};

// Cargo features are additive. Catch accidental backend changes in release builds too.
const _: () = assert!(Instance::enabled_backend_features().bits() == Backends::DX12.bits());

fn try_adapters<A, T>(
    mut adapters: Vec<(DeviceType, A)>,
    software_only: bool,
    mut open: impl FnMut(A) -> Result<T>,
) -> Result<T> {
    // Preserve DXGI order within a class. Keep the Windows software adapter (WARP)
    // available even when a hardware adapter enumerates but device creation fails.
    adapters.sort_by_key(|(kind, _)| match kind {
        DeviceType::DiscreteGpu => 0,
        DeviceType::IntegratedGpu => 1,
        DeviceType::VirtualGpu | DeviceType::Other => 2,
        DeviceType::Cpu => 3,
    });
    let mut failures = Vec::new();
    for (kind, adapter) in adapters {
        if software_only && kind != DeviceType::Cpu {
            continue;
        }
        match open(adapter) {
            Ok(result) => return Ok(result),
            Err(error) => failures.push(format!("{error:#}")),
        }
    }
    if failures.is_empty() {
        bail!("사용 가능한 DirectX 12 {}장치가 없습니다.", if software_only { "소프트웨어 " } else { "" });
    }
    bail!("DirectX 12 장치를 열 수 없습니다.\n{}", failures.join("\n"))
}

pub fn setup(software_only: bool) -> Result<WgpuSetupExisting> {
    // Do not inherit WGPU_BACKEND or a custom shader compiler from the host.
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = Backends::DX12;
    descriptor.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::Fxc;
    let instance = Instance::new(descriptor);
    let adapters = pollster::block_on(instance.enumerate_adapters(Backends::DX12))
        .into_iter()
        .map(|adapter| (adapter.get_info().device_type, adapter))
        .collect();
    let (adapter, device, queue) = try_adapters(adapters, software_only, |adapter| {
        let desc = wgpu::DeviceDescriptor {
            label: Some("ARBOR"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&desc))
            .map_err(|error| anyhow::anyhow!("{}: {error}", adapter.get_info().name))?;
        Ok((adapter, device, queue))
    })?;
    Ok(WgpuSetupExisting { instance, adapter, device, queue })
}

#[cfg(test)]
mod tests {
    use super::*;
    use DeviceType::*;

    #[test]
    fn retries_failed_devices_and_stops_on_success() {
        let adapters = vec![(Cpu, "warp"), (IntegratedGpu, "igpu"), (DiscreteGpu, "dgpu")];
        for success in ["dgpu", "igpu", "warp"] {
            let mut attempts = Vec::new();
            let result = try_adapters(adapters.clone(), false, |name| {
                attempts.push(name);
                anyhow::ensure!(name == success, "unavailable");
                Ok(name)
            });
            assert_eq!(result.unwrap(), success);
            assert_eq!(attempts, ["dgpu", "igpu", "warp"][..attempts.len()]);
        }
    }

    #[test]
    fn software_only_skips_hardware_and_reports_missing_warp() {
        assert_eq!(try_adapters(vec![(IntegratedGpu, 1), (Cpu, 2)], true, Ok).unwrap(), 2);
        assert!(try_adapters(vec![(VirtualGpu, 1)], true, Ok).is_err());
        assert!(try_adapters(Vec::<(DeviceType, ())>::new(), false, Ok).is_err());
    }
}
