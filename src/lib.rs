#![feature(array_try_from_fn)]

use crate::d3d11::state_backup::StateBackupD3D11;
use crate::d3d11::wrapper::{Device, DeviceContext, SwapChain};
use crate::state::STATE;
use gw2load::{LogLevel, log};
use std::ffi::{CStr, c_void};
use std::sync::atomic::Ordering;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;

mod d3d11;
mod ipc;
mod loaders;
mod state;

const SHARED_MEMORY_NAME: &CStr = c"DX11OverlaySharedMemory";
const SHARED_BUFFER_SIZE: usize = 3;

const VERTEX_SHADER_CODE: &str = r"
struct VSOutput {
    float4 position : SV_POSITION;
    float2 texcoord : TEXCOORD0;
};

VSOutput main(uint vertexID : SV_VertexID) {
    VSOutput output;
    output.texcoord = float2((vertexID << 1) & 2, vertexID & 2);
    output.position = float4(output.texcoord * float2(2.0f, -2.0f) + float2(-1.0f, 1.0f), 0.0f, 1.0f);
    return output;
}";

const PIXEL_SHADER_CODE: &str = r"
Texture2D overlayTexture : register(t0);
SamplerState linearSampler : register(s0);

struct PSInput {
    float4 position : SV_POSITION;
    float2 texcoord : TEXCOORD0;
};

float4 main(PSInput input) : SV_TARGET {
    return overlayTexture.Sample(linearSampler, input.texcoord);
}";

/// SAFETY:
/// - swap_chain has to be a valid IDXGISwapChain pointer.
/// - device has to be a valid ID3D11Devide pointer.
/// - context has to be a valid ID3D11DeviceContext pointer.
unsafe fn init(
    swap_chain: *mut c_void,
    device: *mut c_void,
    context: *mut c_void,
) -> anyhow::Result<()> {
    // SAFETY: Garuantiteed by the caller to be a valid pointer.
    let swap_chain = unsafe { SwapChain::from_raw(swap_chain) };
    // SAFETY: Garuantiteed by the caller to be a valid pointer.
    let device = unsafe { Device::from_raw(device) };
    // SAFETY: Garuantiteed by the caller to be a valid pointer.
    let context = unsafe { DeviceContext::from_raw(context) };
    STATE.provide_device(swap_chain, device, context)?;
    STATE.create_back_buffer()?;

    STATE.create_shader()?;
    STATE.create_dx_states()?;

    // first try to open the shared_memory
    // this is allowed to fail, cause we can always retry it.
    // also will fail if blish is not turned on at this point.
    if STATE.open_shared_memory().is_ok() {
        // Is allowed to fail, cause we can always retry it.
        STATE.open_shared_textures().ok();
    }

    Ok(())
}

unsafe extern "C-unwind" fn present(_swap_chain: *const ()) {
    let Some(state) = STATE.get() else {
        tracing::warn!("State is not fully initialized");
        log(
            LogLevel::Err,
            &format!("State is not fully initialized: {}", STATE.get_flags()),
        );
        return;
    };

    let current_id = state.blish.current_handle_idx.load(Ordering::Relaxed);

    if current_id == -1 {
        log(LogLevel::Warn, "No current handle index, skipping present");
        return;
    }

    let context = &state.device.context;
    let _d3d11_backup = StateBackupD3D11::new(context);

    log(
        LogLevel::Debug,
        &format!("Presenting frame with handle index: {}", current_id),
    );

    // Set our render target
    // Clone is cheap and just does an AddRef. And it will be dropped (Release) quickly.
    context.om_set_render_targets(
        std::slice::from_ref(&Some(state.buffer.back_buffer_rtv.clone())),
        None,
    );

    // set shaders
    context.vs_set_shader(Some(&state.shader.vertex_shader), Vec::new().as_ref());
    context.ps_set_shader(Some(&state.shader.pixel_shader), Vec::new().as_ref());

    // Set blend state for alpha blending
    context.om_set_blend_state(
        Some(&state.texture.blend_state),
        Some(&[0.0, 0.0, 0.0, 0.0]),
        0xFFFFFFFF,
    );

    // Set overlay texture and sampler
    context.ps_set_shader_resources(
        0,
        Some(
            state.shared_textures.shared_textures[current_id as usize]
                .1
                .clone(),
        ),
    );
    context.ps_set_samplers(0, Some(state.texture.sampler_state.clone()));

    // Set primitive topology
    // SAFETY: I have no idea why Microsoft made this unsafe.
    unsafe { context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST) };
    // SAFETY: I have no idea why Microsoft made this unsafe.
    unsafe { context.IASetInputLayout(None) };

    // Draw fullscreen triangle
    unsafe { context.Draw(3, 0) };
}

unsafe extern "C-unwind" fn pre_buffer_resize(
    _swap_chain: *const (),
    _width: u32,
    _height: u32,
    _format: u32,
) {
    STATE.reset_back_buffer();
}

/// This function should be called AFTER the swap chain has been resized.
/// It can be used in hooks and callbacks.
/// This has a similar signature as `IDXGISwapChain::ResizeBuffers`.
///
/// # SAFETY
/// Should be directly called from a hook or callback.
unsafe extern "C-unwind" fn post_buffer_resize(
    _swap_chain: *const (),
    _width: u32,
    _height: u32,
    _format: u32,
) {
    if let Err(err) = STATE.create_back_buffer() {
        tracing::error!("Failed to recreate back buffers after resize: {err}");
        log(
            LogLevel::Err,
            &format!("Failed to recreate back buffers after resize: {err}"),
        );
    }
}

fn release() {
    STATE.reset();
}
