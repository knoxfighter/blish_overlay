use crate::d3d11::state_backup::StateBackupD3D11;
use crate::d3d11::wrapper::ShaderCompilerTargets::{ps_5_0, vs_5_0};
use crate::d3d11::wrapper::{Device, DeviceContext, SwapChain, d3d_compile};
use crate::ipc::BlishIPC;
use anyhow::anyhow;
use gw2load::{LogLevel, log};
use std::cell::UnsafeCell;
use std::ffi::{CStr, c_void};
use std::ops::DerefMut;
use std::sync::atomic::Ordering;
use windows::Win32::Foundation::TRUE;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BLEND_DESC, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD,
    D3D11_BLEND_SRC_ALPHA, D3D11_BLEND_ZERO, D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_COMPARISON_NEVER,
    D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_FLOAT32_MAX, D3D11_SAMPLER_DESC,
    D3D11_TEXTURE_ADDRESS_CLAMP, ID3D11BlendState, ID3D11PixelShader, ID3D11RenderTargetView,
    ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
};

mod d3d11;
mod ipc;
mod loaders;

const SHARED_MEMORY_NAME: &CStr = c"DX11OverlaySharedMemory";
const SHARED_BUFFER_SIZE: usize = 3;

#[derive(Default)]
struct State {
    // DX11 Context
    swap_chain: Option<SwapChain>,
    device: Option<Device>,
    context: Option<DeviceContext>,

    // Local backend resources
    back_buffer: Option<ID3D11Texture2D>,
    back_buffer_rtv: Option<ID3D11RenderTargetView>,
    pixel_shader: Option<ID3D11PixelShader>,
    vertex_shader: Option<ID3D11VertexShader>,
    blend_state: Option<ID3D11BlendState>,
    sampler_state: Option<ID3D11SamplerState>,

    // Shared resources
    blish_ipc: Option<BlishIPC>,
    shared_textures: [Option<ID3D11Texture2D>; SHARED_BUFFER_SIZE],
    shared_textures_srv: [Option<ID3D11ShaderResourceView>; SHARED_BUFFER_SIZE],
    current_shared_handle_version: i32,
}

struct Static<T>(UnsafeCell<T>);
unsafe impl Sync for Static<Option<State>> {}

impl<T> Static<T> {
    unsafe fn get(&self) -> &T {
        unsafe { &*self.0.get() }
    }
    unsafe fn get_mut(&self) -> &mut T {
        unsafe { &mut *self.0.get() }
    }
}

// static mut STATE: OnceLock<State> = OnceLock::new();
// static STATE: Mutex<Option<State>> = Mutex::new(None);
static STATE: Static<Option<State>> = Static(UnsafeCell::new(None));

const VERTEX_SHADER_CODE: &str = r"
struct VSOutput {
    float4 position : SV_POSITION;
    float2 texcoord : TEXCOORD0;
};

VSOutput main(uint vertexID : SV_VertexID) {
    float2 positions[4] = {
        float2(-1.0f, -1.0f),
        float2(-1.0f,  1.0f),
        float2( 1.0f, -1.0f),
        float2( 1.0f,  1.0f)
    };

    float2 texcoords[4] = {
        float2(0.0f, 1.0f),
        float2(0.0f, 0.0f),
        float2(1.0f, 1.0f),
        float2(1.0f, 0.0f)
    };

    VSOutput output;
    output.position = float4(positions[vertexID], 0.0f, 1.0f);
    output.texcoord = texcoords[vertexID];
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
    let state = unsafe { STATE.get_mut() };
    if state.is_none() {
        *state = Some(State::default());
    }
    let mut state = state.as_mut().unwrap();

    // SAFETY: Garuantiteed by the caller to be a valid pointer.
    state.device = unsafe { Some(Device::from_raw(device)) };
    // SAFETY: Garuantiteed by the caller to be a valid pointer.
    state.context = unsafe { Some(DeviceContext::from_raw(context)) };
    // SAFETY: Garuantiteed by the caller to be a valid pointer.
    state.swap_chain = unsafe { Some(SwapChain::from_raw(swap_chain)) };

    create_shader(state.deref_mut())?;

    let device = state.device.as_ref().unwrap();

    // Create blend state
    let mut blend_state_desc: D3D11_BLEND_DESC = Default::default();
    blend_state_desc.RenderTarget[0].BlendEnable = TRUE;
    blend_state_desc.RenderTarget[0].SrcBlend = D3D11_BLEND_SRC_ALPHA;
    blend_state_desc.RenderTarget[0].DestBlend = D3D11_BLEND_INV_SRC_ALPHA;
    blend_state_desc.RenderTarget[0].BlendOp = D3D11_BLEND_OP_ADD;
    blend_state_desc.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_ONE;
    blend_state_desc.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_ZERO;
    blend_state_desc.RenderTarget[0].BlendOpAlpha = D3D11_BLEND_OP_ADD;
    blend_state_desc.RenderTarget[0].RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;

    state.blend_state = device.create_blend_state(blend_state_desc)?;

    let sampler_state_desc: D3D11_SAMPLER_DESC = D3D11_SAMPLER_DESC {
        Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
        MaxAnisotropy: 1,
        ComparisonFunc: D3D11_COMPARISON_NEVER,
        MinLOD: 0.0,
        MaxLOD: D3D11_FLOAT32_MAX,
        ..Default::default()
    };

    state.sampler_state = device.create_sampler_state(sampler_state_desc)?;

    if open_shared_memory(state.deref_mut()).is_ok() {
        open_shared_textures(state.deref_mut())?;
    }

    let swap_chain = state.swap_chain.as_ref().unwrap();
    state.back_buffer = Some(
        swap_chain
            .get_buffer(0)
            .map_err(|e| anyhow!("Failed to get swap chain buffer: {}", e))?,
    );

    let back_buffer = state.back_buffer.as_ref().unwrap();
    let device = state.device.as_ref().unwrap();
    state.back_buffer_rtv = device.create_render_target_view(back_buffer, None)?;

    Ok(())
}

fn create_shader(state: &mut State) -> anyhow::Result<()> {
    let vertex_shader = d3d_compile(
        VERTEX_SHADER_CODE,
        None::<&CStr>,
        None,
        Some(c"main"),
        vs_5_0,
        0,
        0,
    )?;

    let device = state.device.as_ref().unwrap();
    state.vertex_shader = device.create_vertex_shader(vertex_shader)?;

    let pixel_shader = d3d_compile(
        PIXEL_SHADER_CODE,
        None::<&CStr>,
        None,
        Some(c"main"),
        ps_5_0,
        0,
        0,
    )?;

    state.pixel_shader = device.create_pixel_shader(pixel_shader)?;

    Ok(())
}

fn open_shared_memory(state: &mut State) -> anyhow::Result<()> {
    state.blish_ipc = Some(BlishIPC::new()?);
    Ok(())
}

fn open_shared_textures(state: &mut State) -> anyhow::Result<()> {
    let data = state
        .blish_ipc
        .as_ref()
        .ok_or(anyhow!("Shared memory not initialized"))?;

    if data.handle_version == 0 {
        return Err(anyhow!("Shared memory version mismatch"));
    }

    for i in 0..SHARED_BUFFER_SIZE {
        let texture_handle = data.shared_handles[i];
        if texture_handle.0.is_null() {
            continue;
        }

        let device = state.device.as_ref().unwrap();
        log(
            LogLevel::Debug,
            &format!("Opening shared texture {}: {:p}", i, texture_handle.0),
        );

        state.shared_textures[i] = device.open_shared_resource(texture_handle)?;
        state.shared_textures_srv[i] =
            device.create_shader_resource_view(state.shared_textures[i].as_ref().unwrap(), None)?;

        log(LogLevel::Debug, &format!("Opened shared texture {}", i));
    }

    state.current_shared_handle_version = data.handle_version;

    Ok(())
}

unsafe extern "C-unwind" fn present(_swap_chain: *const ()) {
    let state = unsafe { STATE.get_mut().as_mut().unwrap() };

    if let Err(err) = assure_texture(state) {
        tracing::error!("Failed to assure shared texture: {}", err);
        log(
            LogLevel::Err,
            &format!("Failed to assure shared texture: {}", err),
        );
        return;
    }

    let current_id = state
        .blish_ipc
        .as_ref()
        .unwrap()
        .current_handle_idx
        .load(Ordering::Relaxed);
    if current_id == -1 {
        log(LogLevel::Warn, "No current handle index, skipping present");
        return;
    }

    let context = state.context.as_mut().unwrap();
    let d3d11_backup = StateBackupD3D11::new(context);

    log(
        LogLevel::Debug,
        &format!("Presenting frame with handle index: {}", current_id),
    );

    // Set our render target
    context.om_set_render_targets(std::slice::from_ref(&state.back_buffer_rtv), None);

    // set shaders
    context.vs_set_shader(state.vertex_shader.as_ref(), vec![]);
    context.ps_set_shader(state.pixel_shader.as_ref(), vec![]);

    // Set blend state for alpha blending
    context.om_set_blend_state(
        state.blend_state.as_ref(),
        Some(&[0.0, 0.0, 0.0, 0.0]),
        0xFFFFFFFF,
    );

    // Set overlay texture and sampler
    context.ps_set_shader_resources(0, state.shared_textures_srv[current_id as usize].clone());
    context.ps_set_samplers(0, state.sampler_state.clone());

    // Set primitive topology
    // SAFETY: I have no idea why Microsoft made this unsafe.
    unsafe { context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP) };
    // SAFETY: I have no idea why Microsoft made this unsafe.
    unsafe { context.IASetInputLayout(None) };

    // Draw fullscreen quad (4 vertices, triangle strip)
    unsafe { context.Draw(4, 0) };

    d3d11_backup.restore(context);
}

fn assure_texture(
    state: &mut State,
) -> Result<(), Box<dyn std::error::Error + Send + Sync + 'static>> {
    if state.blish_ipc.is_none() {
        open_shared_memory(state)?;
    }

    let data = state.blish_ipc.as_ref().unwrap();
    if state.current_shared_handle_version != data.handle_version {
        open_shared_textures(state)?;
    }

    Ok(())
}

/// This function should be called AFTER the swap chain has been resized.
/// It can be used in hooks and callbacks.
/// This has a similar signature as `IDXGISwapChain::ResizeBuffers`.
///
/// # SAFETY
/// Should be directly called from a hook or callback.
unsafe extern "C-unwind" fn post_buffer_resize(
    swap_chain: *const (),
    _width: u32,
    _height: u32,
    _format: u32,
) {
    let state = unsafe { STATE.get_mut().as_mut().unwrap() };

    let swap_chain_state = state.swap_chain.as_ref();
    // If swapchain is not there, we are not initialized
    if swap_chain_state.is_none() {
        log(LogLevel::Warn, "Swapchain not initialized, skipping resize");
        return;
    }

    let swap_chain_state = swap_chain_state.unwrap();
    if !swap_chain_state.is(swap_chain) {
        log(
            LogLevel::Warn,
            "Resize called on wrong swapchain, skipping resize",
        );
        return;
    }

    let buffer = swap_chain_state.get_buffer(0);
    if buffer.is_err() {
        log(
            LogLevel::Warn,
            "Failed to get swapchain buffer, skipping resize",
        );
        return;
    }
    state.back_buffer = buffer.ok();
    let device = state.device.as_ref();
    if device.is_none() {
        log(LogLevel::Warn, "Device not initialized, skipping resize");
        return;
    }
    let rtv = device
        .unwrap()
        .create_render_target_view(state.back_buffer.as_ref().unwrap(), None);
    if rtv.is_err() {
        log(
            LogLevel::Warn,
            "Failed to create render target view, skipping resize",
        );
        return;
    }
    state.back_buffer_rtv = rtv.unwrap();
}

unsafe extern "C-unwind" fn pre_buffer_resize(
    _swap_chain: *const (),
    _width: u32,
    _height: u32,
    _format: u32,
) {
    let state = unsafe { STATE.get_mut() }.as_mut().unwrap();
    state.back_buffer = None;
    state.back_buffer_rtv = None;
}

fn release() {
    unsafe {
        // This drops all COM objects and therefore calls Release() on them.
        let _ = STATE.get_mut().take();
    }
}
