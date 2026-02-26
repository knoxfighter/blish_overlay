use crate::d3d11state_backup::StateBackupD3D11;
use crate::ipc::BlishIPC;
use gw2load::{LogLevel, log};
use std::cell::UnsafeCell;
use std::ffi::{CStr, c_void};
use std::ops::DerefMut;
use std::sync::atomic::Ordering;
use windows::Win32::Foundation::TRUE;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP, ID3DBlob};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BLEND_DESC, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD,
    D3D11_BLEND_SRC_ALPHA, D3D11_BLEND_ZERO, D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_COMPARISON_NEVER,
    D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_FLOAT32_MAX, D3D11_SAMPLER_DESC,
    D3D11_TEXTURE_ADDRESS_CLAMP, ID3D11BlendState, ID3D11Device, ID3D11DeviceContext,
    ID3D11PixelShader, ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView,
    ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::IDXGISwapChain;
use windows_core::{Interface, s};

mod d3d11state_backup;
mod ipc;
mod loaders;

const SHARED_MEMORY_NAME: &CStr = c"DX11OverlaySharedMemory";
const SHARED_BUFFER_SIZE: usize = 3;

#[derive(Default)]
struct State {
    // DX11 Context
    device: *mut c_void,
    context: *mut c_void,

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

impl State {
    fn device(&self) -> Option<&ID3D11Device> {
        unsafe { ID3D11Device::from_raw_borrowed(&self.device) }
    }
    fn context(&self) -> Option<&ID3D11DeviceContext> {
        unsafe { ID3D11DeviceContext::from_raw_borrowed(&self.context) }
    }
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

fn init(
    swap_chain: *mut IDXGISwapChain,
    device: *mut c_void,
    context: *mut c_void,
) -> Result<(), Box<dyn std::error::Error + Send + Sync + 'static>> {
    unsafe {
        let state = STATE.get_mut();
        if state.is_none() {
            *state = Some(State::default());
        }
        let mut state = state.as_mut().unwrap();

        state.device = device;
        state.context = context;

        create_shader(state.deref_mut())?;

        let device = ID3D11Device::from_raw_borrowed(&state.device);

        // Create blend state
        let mut blend_state_desc: D3D11_BLEND_DESC = Default::default();
        blend_state_desc.RenderTarget[0].BlendEnable = TRUE;
        blend_state_desc.RenderTarget[0].SrcBlend = D3D11_BLEND_SRC_ALPHA;
        blend_state_desc.RenderTarget[0].DestBlend = D3D11_BLEND_INV_SRC_ALPHA;
        blend_state_desc.RenderTarget[0].BlendOp = D3D11_BLEND_OP_ADD;
        blend_state_desc.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_ONE;
        blend_state_desc.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_ZERO;
        blend_state_desc.RenderTarget[0].BlendOpAlpha = D3D11_BLEND_OP_ADD;
        blend_state_desc.RenderTarget[0].RenderTargetWriteMask =
            D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;

        let res = device
            .unwrap()
            .CreateBlendState(&blend_state_desc, Some(&mut state.blend_state));
        if res.is_err() {
            return Err("Failed to create blend state".into());
        }

        let mut sampler_state_desc: D3D11_SAMPLER_DESC = Default::default();
        sampler_state_desc.Filter = D3D11_FILTER_MIN_MAG_MIP_LINEAR;
        sampler_state_desc.AddressU = D3D11_TEXTURE_ADDRESS_CLAMP;
        sampler_state_desc.AddressV = D3D11_TEXTURE_ADDRESS_CLAMP;
        sampler_state_desc.AddressW = D3D11_TEXTURE_ADDRESS_CLAMP;
        sampler_state_desc.MaxAnisotropy = 1;
        sampler_state_desc.ComparisonFunc = D3D11_COMPARISON_NEVER;
        sampler_state_desc.MinLOD = 0.0;
        sampler_state_desc.MaxLOD = D3D11_FLOAT32_MAX;

        let res = device
            .unwrap()
            .CreateSamplerState(&sampler_state_desc, Some(&mut state.sampler_state));
        if res.is_err() {
            return Err("Failed to create sampler state".into());
        }

        if open_shared_memory(state.deref_mut()).is_ok() {
            open_shared_textures(state.deref_mut())?;
        }

        let swap_chain = swap_chain as _;
        let swap_chain = IDXGISwapChain::from_raw_borrowed(&swap_chain).unwrap();
        state.back_buffer = Some(
            swap_chain
                .GetBuffer(0)
                .map_err(|e| format!("Failed to get swap chain buffer: {}", e))?,
        );
        let back_buffer = state.back_buffer.as_ref().unwrap().clone();
        let device = ID3D11Device::from_raw_borrowed(&state.device);
        device
            .unwrap()
            .CreateRenderTargetView(&back_buffer, None, Some(&mut state.back_buffer_rtv))
            .map_err(|e| format!("Failed to create render target view: {}", e))?;

        Ok(())
    }
}

fn get_err_from_buffer(error_blob: Option<&'_ ID3DBlob>) -> &'_ str {
    unsafe {
        if let Some(error) = error_blob {
            let ptr = error.GetBufferPointer();
            let len = error.GetBufferSize();
            std::str::from_utf8_unchecked(std::slice::from_raw_parts(ptr as *const _, len))
        } else {
            "Unknown error"
        }
    }
}

fn create_shader(
    state: &mut State,
) -> Result<(), Box<dyn std::error::Error + Send + Sync + 'static>> {
    let mut vs_blob: Option<ID3DBlob> = None;
    let mut error_blob: Option<ID3DBlob> = None;

    unsafe {
        D3DCompile(
            VERTEX_SHADER_CODE.as_ptr() as *const _,
            VERTEX_SHADER_CODE.len(),
            None,
            None,
            None,
            s!("main"),
            s!("vs_5_0"),
            0,
            0,
            &mut vs_blob,
            Some(&mut error_blob),
        )
        .map_err(|e| {
            format!(
                "Shader compilation failed: {} - {}",
                e,
                get_err_from_buffer(error_blob.as_ref())
            )
        })?;

        let blob = vs_blob.expect("Shader compilation failed");

        let device = ID3D11Device::from_raw_borrowed(&state.device);
        device
            .unwrap()
            .CreateVertexShader(
                std::slice::from_raw_parts(
                    blob.GetBufferPointer() as *const _,
                    blob.GetBufferSize(),
                ),
                None,
                Some(&mut state.vertex_shader),
            )
            .map_err(|e| format!("Failed to create vertex shader: {}", e))?;

        let mut ps_blob: Option<ID3DBlob> = None;
        let mut error_blob: Option<ID3DBlob> = None;

        D3DCompile(
            PIXEL_SHADER_CODE.as_ptr() as *const _,
            PIXEL_SHADER_CODE.len(),
            None,
            None,
            None,
            s!("main"),
            s!("ps_5_0"),
            0,
            0,
            &mut ps_blob,
            Some(&mut error_blob),
        )
        .map_err(|e| {
            format!(
                "Shader compilation failed: {} - {}",
                e,
                get_err_from_buffer(error_blob.as_ref())
            )
        })?;

        let blob = ps_blob.expect("Shader compilation failed");

        device
            .unwrap()
            .CreatePixelShader(
                std::slice::from_raw_parts(
                    blob.GetBufferPointer() as *const _,
                    blob.GetBufferSize(),
                ),
                None,
                Some(&mut state.pixel_shader),
            )
            .map_err(|e| format!("Failed to create pixel shader: {}", e))?;
    }

    Ok(())
}

fn open_shared_memory(
    state: &mut State,
) -> Result<(), Box<dyn std::error::Error + Send + Sync + 'static>> {
    state.blish_ipc = Some(BlishIPC::new()?);
    Ok(())
}

fn open_shared_textures(
    state: &mut State,
) -> Result<(), Box<dyn std::error::Error + Send + Sync + 'static>> {
    let data = state
        .blish_ipc
        .as_ref()
        .ok_or("Shared memory not initialized")?;

    if data.handle_version == 0 {
        return Err("Shared memory version mismatch".into());
    }

    for i in 0..SHARED_BUFFER_SIZE {
        let texture_handle = data.shared_handles[i];
        if texture_handle.0.is_null() {
            continue;
        }

        unsafe {
            let device = ID3D11Device::from_raw_borrowed(&state.device).unwrap();
            log(
                LogLevel::Debug,
                &format!("Opening shared texture {}: {:p}", i, texture_handle.0),
            );
            device
                .OpenSharedResource(texture_handle, &mut state.shared_textures[i])
                .map_err(|e| format!("Failed to open shared texture: {}", e))?;

            device
                .CreateShaderResourceView(
                    state.shared_textures[i].as_ref().unwrap(),
                    None,
                    Some(&mut state.shared_textures_srv[i]),
                )
                .map_err(|e| {
                    format!(
                        "Failed to create shader resource view for shared texture: {}",
                        e
                    )
                })?;
            log(LogLevel::Debug, &format!("Opened shared texture {}", i));
        }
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

    let context = state.context().unwrap();
    let d3d11_backup = StateBackupD3D11::new(context);

    log(
        LogLevel::Debug,
        &format!("Presenting frame with handle index: {}", current_id),
    );

    unsafe {
        // Set our render target
        context.OMSetRenderTargets(Some(&[state.back_buffer_rtv.clone()]), None);

        // set shaders
        context.VSSetShader(state.vertex_shader.as_ref(), None);
        context.PSSetShader(state.pixel_shader.as_ref(), None);

        // Set blend state for alpha blending
        context.OMSetBlendState(
            state.blend_state.as_ref(),
            Some(&[0.0, 0.0, 0.0, 0.0]),
            0xFFFFFFFF,
        );

        // Set overlay texture and sampler
        context.PSSetShaderResources(
            0,
            Some(&[state.shared_textures_srv[current_id as usize].clone()]),
        );
        context.PSSetSamplers(0, Some(&[state.sampler_state.clone()]));

        // Set primitive topology
        context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
        context.IASetInputLayout(None);

        // Draw fullscreen quad (4 vertices, triangle strip)
        context.Draw(4, 0);
    }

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

unsafe extern "C-unwind" fn post_buffer_resize(
    swap_chain: *const (),
    _width: u32,
    _height: u32,
    _format: u32,
) { unsafe {
    let swap_chain = swap_chain as _;
    let swap_chain = IDXGISwapChain::from_raw_borrowed(&swap_chain).unwrap();

    let state = STATE.get_mut().as_mut().unwrap();

    state.back_buffer = swap_chain.GetBuffer(0).ok();
    let device = ID3D11Device::from_raw_borrowed(&state.device).unwrap();
    device
        .CreateRenderTargetView(
            state.back_buffer.as_ref().unwrap(),
            None,
            Some(&mut state.back_buffer_rtv),
        )
        .ok();
}}

unsafe extern "C-unwind" fn pre_buffer_resize(
    _swap_chain: *const (),
    _width: u32,
    _height: u32,
    _format: u32,
) { unsafe {
    let state = STATE.get_mut().as_mut().unwrap();
    state.back_buffer = None;
    state.back_buffer_rtv = None;
}}

fn release() {
    unsafe {
        // This drops all COM objects and therefore calls Release() on them.
        let _ = STATE.get_mut().take();
    }
}
