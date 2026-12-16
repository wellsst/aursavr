//! `/warm`: builds the renderer once, with no window, and exits. The graphics
//! driver keeps the compiled shader, so the saver's next start does not spend
//! most of a minute building it. `scripts/install.ps1` runs the installed
//! file this way.

use crate::render::Renderer;
use std::sync::{Arc, Mutex};

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    // The same choice of adapter as the saver.
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        ..Default::default()
    }))?;
    // The saver does not render on a software adapter, so there is nothing to build.
    if adapter.get_info().device_type == wgpu::DeviceType::Cpu {
        return Ok(());
    }
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("warm-up device"),
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))?;
    let failure = Arc::new(Mutex::new(None));
    let slot = failure.clone();
    device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
        slot.lock().unwrap().get_or_insert(e.to_string());
    }));
    // Both forms a screen's surface can take; the second is mostly cached.
    for format in [wgpu::TextureFormat::Bgra8UnormSrgb, wgpu::TextureFormat::Bgra8Unorm] {
        Renderer::new(&device, &queue, format);
    }
    let failure = failure.lock().unwrap().take();
    match failure {
        Some(e) => Err(e.into()),
        None => Ok(()),
    }
}
