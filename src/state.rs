use crate::d3d11::wrapper::ShaderCompilerTargets::{ps_5_0, vs_5_0};
use crate::d3d11::wrapper::{Device, DeviceContext, SwapChain, d3d_compile};
use crate::ipc::BlishIPC;
use crate::{PIXEL_SHADER_CODE, SHARED_BUFFER_SIZE, VERTEX_SHADER_CODE};
use anyhow::anyhow;
use blish_macros::bitflags;
use enumflags2::{BitFlag, BitFlags};
use gw2load::{LogLevel, log};
use std::ffi::CStr;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicU64, Ordering};
use windows::Win32::Foundation::TRUE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BLEND_DESC, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD,
    D3D11_BLEND_SRC_ALPHA, D3D11_BLEND_ZERO, D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_COMPARISON_NEVER,
    D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_FLOAT32_MAX, D3D11_SAMPLER_DESC,
    D3D11_TEXTURE_ADDRESS_CLAMP, ID3D11BlendState, ID3D11PixelShader, ID3D11RenderTargetView,
    ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
};

pub(crate) struct DeviceState {
    pub swap_chain: SwapChain,
    pub device: Device,
    pub context: DeviceContext,
}
pub(crate) struct BackBufferState {
    pub back_buffer: ID3D11Texture2D,
    pub back_buffer_rtv: ID3D11RenderTargetView,
}
pub(crate) struct ShaderState {
    pub pixel_shader: ID3D11PixelShader,
    pub vertex_shader: ID3D11VertexShader,
}
pub(crate) struct TextureState {
    pub blend_state: ID3D11BlendState,
    pub sampler_state: ID3D11SamplerState,
}
pub(crate) struct SharedTexturesState {
    pub shared_textures: [(ID3D11Texture2D, ID3D11ShaderResourceView); SHARED_BUFFER_SIZE],
    pub current_shared_handle_version: i32,
}

static mut DEVICE: MaybeUninit<DeviceState> = MaybeUninit::uninit();
static mut BUFFER: MaybeUninit<BackBufferState> = MaybeUninit::uninit();
static mut SHADER: MaybeUninit<ShaderState> = MaybeUninit::uninit();
static mut TEXTURE: MaybeUninit<TextureState> = MaybeUninit::uninit();
static mut BLISH: MaybeUninit<BlishIPC> = MaybeUninit::uninit();
static mut SHARED_TEXTURES: MaybeUninit<SharedTexturesState> = MaybeUninit::uninit();
pub(crate) static STATE: State = State::uninit();

#[bitflags]
#[repr(u64)]
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum StateMarker {
    Device,
    BackBuffer,
    Shader,
    Texture,
    BlishIpc,
    SharedTextures,
}

pub(crate) struct Initialized<'a> {
    pub device: &'a DeviceState,
    pub buffer: &'a BackBufferState,
    pub shader: &'a ShaderState,
    pub texture: &'a TextureState,
    pub blish: &'a BlishIPC,
    pub shared_textures: &'a SharedTexturesState,
}

pub(crate) struct State(AtomicU64);

impl Drop for State {
    fn drop(&mut self) {
        self.reset()
    }
}

impl State {
    pub(crate) fn get_flags(&self) -> BitFlags<StateMarker, u64> {
        StateMarker::from_bits_truncate(self.0.load(Ordering::Relaxed))
    }

    fn insert_flags(&self, flags: impl Into<BitFlags<StateMarker>>) {
        self.0.fetch_or(flags.into().bits(), Ordering::Relaxed);
    }

    fn remove_flags(&self, flags: impl Into<BitFlags<StateMarker>>) {
        self.0.fetch_and(flags.into().bits(), Ordering::Relaxed);
    }

    const fn uninit() -> Self {
        Self(AtomicU64::new(0))
    }

    pub(crate) fn reset(&self) {
        let state_flag = self.get_flags();
        if state_flag.contains(StateMarker::SharedTextures) {
            // SAFETY: init checked by StateMarker above
            // We ignore "mutable reference to mutable static", it is only accessed single threaded.
            #[expect(static_mut_refs)]
            unsafe {
                SHARED_TEXTURES.assume_init_drop()
            };
        }

        if state_flag.contains(StateMarker::BlishIpc) {
            // SAFETY: init checked by StateMarker above
            // We ignore "mutable reference to mutable static", it is only accessed single threaded.
            #[expect(static_mut_refs)]
            unsafe {
                BLISH.assume_init_drop()
            };
        }

        if state_flag.contains(StateMarker::Texture) {
            // SAFETY: init checked by StateMarker above
            // We ignore "mutable reference to mutable static", it is only accessed single threaded.
            #[expect(static_mut_refs)]
            unsafe {
                TEXTURE.assume_init_drop()
            };
        }

        if state_flag.contains(StateMarker::Shader) {
            // SAFETY: init checked by StateMarker above
            // We ignore "mutable reference to mutable static", it is only accessed single threaded.
            #[expect(static_mut_refs)]
            unsafe {
                SHADER.assume_init_drop()
            };
        }

        if state_flag.contains(StateMarker::BackBuffer) {
            // SAFETY: init checked by StateMarker above
            // We ignore "mutable reference to mutable static", it is only accessed single threaded.
            #[expect(static_mut_refs)]
            unsafe {
                BUFFER.assume_init_drop()
            };
        }

        if state_flag.contains(StateMarker::Device) {
            // SAFETY: init checked by StateMarker above
            // We ignore "mutable reference to mutable static", it is only accessed single threaded.
            #[expect(static_mut_refs)]
            unsafe {
                DEVICE.assume_init_drop()
            };
        }

        self.0.store(0, Ordering::Relaxed);
    }

    pub(crate) fn reset_back_buffer(&self) {
        if self.get_flags().contains(StateMarker::BackBuffer) {
            // SAFETY: init checked by StateMarker above
            // We ignore "mutable reference to mutable static", it is only accessed single threaded.
            #[expect(static_mut_refs)]
            unsafe {
                BUFFER.assume_init_drop()
            };

            self.remove_flags(StateMarker::BackBuffer);
        }
    }

    pub(crate) fn provide_device(
        &self,
        swap_chain: SwapChain,
        device: Device,
        context: DeviceContext,
    ) -> anyhow::Result<()> {
        if self.get_flags().contains(StateMarker::Device) {
            return Err(anyhow!("Called with wrong state"));
        }

        let device = DeviceState {
            swap_chain,
            device,
            context,
        };

        self.insert_flags(StateMarker::Device);

        // SAFETY:
        // DEVICE is checked to be uninitialized by the StateMarker above.
        // References to the mutable static are safe, since this program is always single threaded.
        unsafe { (&raw mut DEVICE).write(MaybeUninit::new(device)) };

        Ok(())
    }

    pub(crate) fn create_back_buffer(&self) -> anyhow::Result<()> {
        let flags = self.get_flags();
        if !flags.contains(StateMarker::Device) || flags.contains(StateMarker::BackBuffer) {
            return Err(anyhow!("Called with wrong state"));
        }

        // SAFETY: DEVICE is checked to be initialized by the StateMarker above.
        let device_state = unsafe { &*(&raw mut DEVICE as *mut DeviceState) };

        // Get Back Buffer and create Render Target View for it.
        let back_buffer: ID3D11Texture2D = device_state.swap_chain.get_buffer(0)?;
        let back_buffer_rtv = device_state
            .device
            .create_render_target_view(&back_buffer, None)?;

        let buffer_state = BackBufferState {
            back_buffer,
            back_buffer_rtv,
        };

        self.insert_flags(StateMarker::Shader);

        // SAFETY:
        // SHADER is checked to be uninitialized by the StateMarker above.
        // References to the mutable static are safe, since this program is always single threaded.
        unsafe { (&raw mut BUFFER).write(MaybeUninit::new(buffer_state)) };

        Ok(())
    }

    pub(crate) fn create_shader(&self) -> anyhow::Result<()> {
        let flags = self.get_flags();
        if !flags.contains(StateMarker::Device) || flags.contains(StateMarker::Shader) {
            return Err(anyhow!("Called with wrong state"));
        }

        let vertex_shader = d3d_compile(
            VERTEX_SHADER_CODE,
            None::<&CStr>,
            None,
            Some(c"main"),
            vs_5_0,
            0,
            0,
        )?;

        // SAFETY: DEVICE is checked to be initialized by the StateMarker above.
        let device_state = unsafe { &*(&raw mut DEVICE as *mut DeviceState) };
        let vertex_shader = device_state.device.create_vertex_shader(vertex_shader)?;

        let pixel_shader = d3d_compile(
            PIXEL_SHADER_CODE,
            None::<&CStr>,
            None,
            Some(c"main"),
            ps_5_0,
            0,
            0,
        )?;

        let pixel_shader = device_state.device.create_pixel_shader(pixel_shader)?;

        log(LogLevel::Debug, "State Device -> ShadersCreate");
        let shader_state = ShaderState {
            pixel_shader,
            vertex_shader,
        };

        self.insert_flags(StateMarker::Shader);

        // SAFETY:
        // SHADER is checked to be uninitialized by the StateMarker above.
        // References to the mutable static are safe, since this program is always single threaded.
        unsafe { (&raw mut SHADER).write(MaybeUninit::new(shader_state)) };

        Ok(())
    }

    pub(crate) fn create_dx_states(&self) -> anyhow::Result<()> {
        let flags = self.get_flags();
        // check that Device is set, so we can use it and the Texture is unset, so we can set it.
        if !flags.contains(StateMarker::Device) || flags.contains(StateMarker::Texture) {
            return Err(anyhow!("Called with wrong state"));
        }

        // Create blend state
        let mut blend_state_desc: D3D11_BLEND_DESC = Default::default();
        let render_target = &mut blend_state_desc.RenderTarget[0];
        render_target.BlendEnable = TRUE;
        render_target.SrcBlend = D3D11_BLEND_SRC_ALPHA;
        render_target.DestBlend = D3D11_BLEND_INV_SRC_ALPHA;
        render_target.BlendOp = D3D11_BLEND_OP_ADD;
        render_target.SrcBlendAlpha = D3D11_BLEND_ONE;
        render_target.DestBlendAlpha = D3D11_BLEND_ZERO;
        render_target.BlendOpAlpha = D3D11_BLEND_OP_ADD;
        render_target.RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;

        // SAFETY:
        // DEVICE is checked to be initialized by the StateMarker above.
        // References to the mutable static are safe, since this program is always single threaded.
        let device_state = unsafe { &*(&raw mut DEVICE as *mut DeviceState) };

        let blend_state = device_state.device.create_blend_state(blend_state_desc)?;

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

        let sampler_state = device_state
            .device
            .create_sampler_state(sampler_state_desc)?;

        let texture_states = TextureState {
            blend_state,
            sampler_state,
        };

        self.insert_flags(StateMarker::Texture);

        // SAFETY:
        // TEXTURE is checked to be uninitialized by the StateMarker above.
        // References to the mutable static are safe, since this program is always single threaded.
        unsafe { (&raw mut TEXTURE).write(MaybeUninit::new(texture_states)) };

        Ok(())
    }

    pub(crate) fn open_shared_memory(&self) -> anyhow::Result<()> {
        let flags = self.get_flags();
        if flags.contains(StateMarker::BlishIpc) {
            return Err(anyhow!("Called with wrong state"));
        }
        self.insert_flags(StateMarker::BlishIpc);

        // SAFETY:
        // BLISH is checked to be uninitialized by the StateMarker above.
        // References to the mutable static are safe, since this program is always single threaded.
        unsafe { (&raw mut BLISH).write(MaybeUninit::new(BlishIPC::new()?)) };

        Ok(())
    }

    pub(crate) fn open_shared_textures(&self) -> anyhow::Result<()> {
        let flags = self.get_flags();
        // check for Blish and Device, we use them below
        if !flags.contains(StateMarker::BlishIpc | StateMarker::Device)
            || flags.contains(StateMarker::SharedTextures)
        {
            return Err(anyhow!("Called with wrong state"));
        }

        // SAFETY:
        // BLISH is checked to be initialized by the StateMarker above.
        // DEVICE is checked to be initialized by the StateMarker above.
        // References to the mutable static are safe, since this program is always single threaded.
        let data = unsafe { &*(&raw mut BLISH as *mut BlishIPC) };
        let device = unsafe { &*(&raw mut DEVICE as *mut DeviceState) };

        if data.handle_version == 0 {
            return Err(anyhow!("Shared memory version mismatch"));
        }

        let shared_textures = std::array::try_from_fn(|i| {
            let texture_handle = data.shared_handles[i];
            if texture_handle.0.is_null() {
                return Err(anyhow!("Shared texture handle is null {}", i));
            }

            let texture = device.device.open_shared_resource(texture_handle)?;
            let texture_srv = device.device.create_shader_resource_view(&texture, None)?;

            Ok((texture, texture_srv))
        })?;

        let current_shared_handle_version = data.handle_version;

        let state = SharedTexturesState {
            shared_textures,
            current_shared_handle_version,
        };

        self.insert_flags(StateMarker::SharedTextures);

        // SAFETY:
        // SHARED_TEXTURES is checked to be uninitialized by the StateMarker above.
        // References to the mutable static are safe, since this program is always single threaded.
        unsafe { (&raw mut SHARED_TEXTURES).write(MaybeUninit::new(state)) };

        Ok(())
    }

    fn assure_texture(&self) -> anyhow::Result<()> {
        let flags = self.get_flags();
        if !flags.contains(StateMarker::BlishIpc) {
            self.open_shared_memory()?;
        }

        if !flags.contains(StateMarker::SharedTextures) {
            self.open_shared_textures()?;
        }

        Ok(())
    }

    pub(crate) fn get(&'_ self) -> Option<Initialized<'_>> {
        // Using all here to check if all Bitflags are set.
        if !self.get_flags().contains(StateMarker::all()) {
            // ignore result, this is a soft fail, so we can retry next call
            self.assure_texture().ok();
            return None;
        };
        Some(Initialized {
            // using assume_init_ref is not possible, since that would create a shared reference on a mutable static.
            // therefore, we do that manually using a raw reference.
            // device: unsafe { DEVICE.assume_init_ref() },

            // SAFETY:
            // All fields are initialized at this point and checked by the StateMarker above.
            // References to the mutable static are safe, since this program is always single threaded.
            device: unsafe { &*(&raw const DEVICE as *const DeviceState) },
            buffer: unsafe { &*(&raw const BUFFER as *const BackBufferState) },
            shader: unsafe { &*(&raw const SHADER as *const ShaderState) },
            texture: unsafe { &*(&raw const TEXTURE as *const TextureState) },
            blish: unsafe { &*(&raw const BLISH as *mut BlishIPC) },
            shared_textures: unsafe {
                &*(&raw const SHARED_TEXTURES as *const SharedTexturesState)
            },
        })
    }
}
