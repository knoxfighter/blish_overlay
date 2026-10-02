use anyhow::anyhow;
use gw2load::{LogLevel, log};
use std::borrow::Cow;
use std::ffi::{CStr, c_void};
use std::ops::Deref;
use windows::Win32::Foundation::{HANDLE, RECT};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{D3D_SHADER_MACRO, ID3DBlob};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BLEND_DESC, D3D11_RENDER_TARGET_VIEW_DESC, D3D11_SAMPLER_DESC,
    D3D11_SHADER_MAX_INTERFACES, D3D11_SHADER_RESOURCE_VIEW_DESC,
    D3D11_SIMULTANEOUS_RENDER_TARGET_COUNT, D3D11_VIEWPORT, ID3D11BlendState, ID3D11Buffer,
    ID3D11ClassInstance, ID3D11DepthStencilState, ID3D11DepthStencilView, ID3D11Device,
    ID3D11DeviceContext, ID3D11GeometryShader, ID3D11PixelShader, ID3D11RenderTargetView,
    ID3D11Resource, ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D,
    ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::Win32::Graphics::Dxgi::IDXGISwapChain;
use windows_core::{Interface, PCSTR, s};

pub(crate) struct SwapChain(IDXGISwapChain);

impl SwapChain {
    /// This function will take ownership and internally call AddRef.
    /// # SAFETY
    /// `ptr` must be a valid pointer to an `IDXGISwapChain`.
    pub(crate) unsafe fn from_raw(ptr: *mut c_void) -> Self {
        let swap_chain = unsafe { IDXGISwapChain::from_raw(ptr) }.to_owned();
        Self(swap_chain)
    }

    pub(crate) fn get_buffer<T: Interface>(&self, buffer: u32) -> windows::core::Result<T> {
        // SAFETY: `self` is guaranteed to be a valid pointer to an `IDXGISwapChain` when creating this struct.
        unsafe { self.0.GetBuffer(buffer) }
    }

    pub(crate) fn is(&self, ptr: *const ()) -> bool {
        self.0.as_raw() == ptr as _
    }
}

impl Deref for SwapChain {
    type Target = IDXGISwapChain;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

pub(crate) struct Device(ID3D11Device);

impl Device {
    /// This function will take ownership and internally call AddRef.
    /// # SAFETY
    /// `ptr` must be a valid pointer to an `ID3D11Device`.
    pub(crate) unsafe fn from_raw(ptr: *mut c_void) -> Self {
        let device = unsafe { ID3D11Device::from_raw(ptr) }.to_owned();
        Self(device)
    }

    pub(crate) fn create_vertex_shader(
        &self,
        shader_blob: D3DShaderBlob,
    ) -> anyhow::Result<ID3D11VertexShader> {
        let mut out: Option<ID3D11VertexShader> = None;

        // SAFETY:
        // - `self` is guaranteed to be a valid pointer to an `ID3D11Device` when creating this struct.
        // - `shader_blob` is always valid if the D3DCompile succeeds and D3DShaderBlob is created.
        // - `classlinkage` is currently not supported, reevaluate when implemented.
        // - `out` is always valid, since it is created locally.
        unsafe {
            self.0
                .CreateVertexShader(shader_blob.as_slice(), None, Some(&mut out))
        }
        .map_err(|e| anyhow!("Failed to create vertex shader: {e}"))?;

        out.ok_or_else(|| anyhow!("Failed to create vertex shader: out Option None"))
    }

    pub(crate) fn create_pixel_shader(
        &self,
        shader_blob: D3DShaderBlob,
    ) -> anyhow::Result<ID3D11PixelShader> {
        let mut out: Option<ID3D11PixelShader> = None;

        // SAFETY:
        // - `self` is guaranteed to be a valid pointer to an `ID3D11Device` when creating this struct.
        // - `shader_blob` is always valid if the D3DCompile succeeds and D3DShaderBlob is created.
        // - `classlinkage` is currently not supported, reevaluate when implemented.
        // - `out` is always valid, since it is created locally.
        unsafe {
            self.0
                .CreatePixelShader(shader_blob.as_slice(), None, Some(&mut out))
        }
        .map_err(|e| anyhow!("Failed to create pixel shader: {e}"))?;

        out.ok_or_else(|| anyhow!("Failed to create pixel shader: out Option None"))
    }

    pub(crate) fn create_blend_state(
        &self,
        desc: D3D11_BLEND_DESC,
    ) -> anyhow::Result<ID3D11BlendState> {
        let mut out: Option<ID3D11BlendState> = None;
        // SAFETY:
        // `self` is guaranteed to be a valid pointer to an `ID3D11Device` when creating this struct.
        // `desc` is always a valid pointer
        // `out` is always valid, since it is created locally
        unsafe { self.0.CreateBlendState(&desc as _, Some(&mut out)) }?;
        out.ok_or_else(|| anyhow!("Failed to create blend state: out Option None"))
    }

    pub(crate) fn open_shared_resource<T: Interface>(&self, resource: HANDLE) -> anyhow::Result<T> {
        let mut out: Option<T> = None;
        // SAFETY:
        // - `self` is guaranteed to be a valid pointer to an `ID3D11Device` when creating this struct.
        // - `out` is always valid, since it is created locally.
        unsafe { self.0.OpenSharedResource(resource, &mut out) }
            .map_err(|e| anyhow!("Failed to open shared resource: {e}"))?;

        out.ok_or_else(|| anyhow!("Failed to open shared resource: out Option None"))
    }

    /// Currently only supports `ID3D11Texture2D` as Resource.
    pub(crate) fn create_shader_resource_view(
        &self,
        resource: &ID3D11Texture2D,
        resource_view_desc: Option<D3D11_SHADER_RESOURCE_VIEW_DESC>,
    ) -> anyhow::Result<ID3D11ShaderResourceView> {
        let mut out: Option<ID3D11ShaderResourceView> = None;

        // SAFETY:
        // - `self` is guaranteed to be a valid pointer to an `ID3D11Device` when creating this struct.
        // - `resource_view_desc` is always valid, since we take ownership of it.
        // - `out` is always valid, since it is created locally.
        unsafe {
            self.0.CreateShaderResourceView(
                resource,
                resource_view_desc.as_ref().map(|d| d as _),
                Some(&mut out),
            )
        }
        .map_err(|e| anyhow!("Failed to create shader resource view: {e}"))?;

        out.ok_or_else(|| anyhow!("Failed to create shader resource view: out Option None"))
    }

    pub(crate) fn create_sampler_state(
        &self,
        desc: D3D11_SAMPLER_DESC,
    ) -> anyhow::Result<ID3D11SamplerState> {
        let mut out: Option<ID3D11SamplerState> = None;
        // SAFETY:
        // `self` is guaranteed to be a valid pointer to an `ID3D11Device` when creating this struct.
        // `desc` is always a valid pointer
        // `out` is always valid, since it is created locally
        unsafe { self.0.CreateSamplerState(&desc, Some(&mut out)) }?;
        out.ok_or_else(|| anyhow!("Failed to create sampler state: out Option None"))
    }

    pub(crate) fn create_render_target_view<T: windows_core::Param<ID3D11Resource>>(
        &self,
        resource: T,
        desc: Option<D3D11_RENDER_TARGET_VIEW_DESC>,
    ) -> anyhow::Result<ID3D11RenderTargetView> {
        let mut out: Option<ID3D11RenderTargetView> = None;

        // SAFETY:
        // - `resource`: TODO: not sure how to handle safety of type T
        // - `desc` is always valid, since we take ownership of it.
        // - `out` is always valid, since it is created locally.
        unsafe {
            self.0
                .CreateRenderTargetView(resource, desc.as_ref().map(|d| d as _), Some(&mut out))
        }
        .map_err(|e| anyhow!("Failed to create render target view: {e}"))?;

        out.ok_or_else(|| anyhow!("Failed to create render target view: out Option None"))
    }
}

impl Deref for Device {
    type Target = ID3D11Device;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

pub(crate) struct DeviceContext(ID3D11DeviceContext);

impl DeviceContext {
    /// This function will take ownership and internally call AddRef.
    /// # SAFETY
    /// `ptr` must be a valid pointer to an `ID3D11DeviceContext`.
    pub(crate) unsafe fn from_raw(ptr: *mut c_void) -> Self {
        let context = unsafe { ID3D11DeviceContext::from_raw(ptr) }.to_owned();
        Self(context)
    }

    pub(crate) fn om_set_render_targets(
        &self,
        render_targets: &[Option<ID3D11RenderTargetView>],
        depth_stencil: Option<&ID3D11DepthStencilView>,
    ) {
        unsafe {
            self.0
                .OMSetRenderTargets(Some(render_targets), depth_stencil)
        }
    }

    pub(crate) fn vs_set_shader(
        &self,
        shader: Option<&ID3D11VertexShader>,
        class_instances: &Vec<Option<ID3D11ClassInstance>>,
    ) {
        let class_instances = if class_instances.is_empty() {
            None
        } else {
            Some(class_instances.as_slice())
        };

        // SAFETY: slice created from Vec is always valid.
        unsafe { self.0.VSSetShader(shader, class_instances) };
    }

    pub(crate) fn ps_set_shader(
        &self,
        shader: Option<&ID3D11PixelShader>,
        class_instances: &Vec<Option<ID3D11ClassInstance>>,
    ) {
        let class_instances = if class_instances.is_empty() {
            None
        } else {
            Some(class_instances.as_slice())
        };
        // SAFETY: slice created from Vec is always valid.
        unsafe { self.0.PSSetShader(shader, class_instances) };
    }

    pub(crate) fn om_set_blend_state(
        &self,
        blend_state: Option<&ID3D11BlendState>,
        blend_factor: Option<&[f32; 4]>,
        sample_mask: u32,
    ) {
        // SAFETY: i dont know why Microsoft marks this as unsafe.
        unsafe {
            self.0
                .OMSetBlendState(blend_state, blend_factor, sample_mask)
        };
    }

    /// Currently only supports one shader resource view.
    pub(crate) fn ps_set_shader_resources(
        &self,
        start_slot: u32,
        shader_resources: Option<ID3D11ShaderResourceView>,
    ) {
        let shader_resources = Some(shader_resources);
        let shader_resources = shader_resources.as_slice();
        // SAFETY: slice created from single option is always valid.
        unsafe {
            self.0
                .PSSetShaderResources(start_slot, Some(shader_resources))
        };
    }

    /// Currently only supports one sampler state.
    pub(crate) fn ps_get_samplers(&self) -> Option<ID3D11SamplerState> {
        let mut sampler = None;
        // SAFETY: sampler is created locally and used as out variable.
        unsafe {
            self.0
                .PSGetSamplers(0, Some(std::slice::from_mut(&mut sampler)))
        };
        sampler
    }

    /// Currently only supports one sampler state.
    pub(crate) fn ps_set_samplers(&self, start_slot: u32, samplers: Option<ID3D11SamplerState>) {
        let samplers = Some(samplers);
        let samplers = samplers.as_slice();
        // SAFETY: slice created from single option is always valid.
        unsafe { self.0.PSSetSamplers(start_slot, Some(samplers)) };
    }

    pub(crate) fn rs_get_scissor_rects(&self) -> Vec<RECT> {
        // Get the amount of scissor rectangles.
        let mut count = 0;
        // SAFETY: count is created locally and used as out variable.
        unsafe { self.0.RSGetScissorRects(&mut count, None) };

        // Get `count` amount of rects
        let mut out = Vec::with_capacity(count as usize);
        // SAFETY: count contains the amount of triangles and out has enough capacity.
        unsafe { self.0.RSGetScissorRects(&mut count, Some(out.as_mut_ptr())) };
        // SAFETY: len is set to the amount of triangles.
        unsafe { out.set_len(count as usize) };
        out
    }

    pub(crate) fn rs_set_scissor_rects(&self, rects: &Vec<RECT>) {
        // SAFETY: rects is always valid, even when its empty.
        unsafe { self.0.RSSetScissorRects(Some(rects.as_slice())) };
    }

    pub(crate) fn rs_get_viewports(&self) -> Vec<D3D11_VIEWPORT> {
        // Get the amount of viewports.
        let mut count = 0;
        // SAFETY: count is created locally and used as out variable.
        unsafe { self.0.RSGetViewports(&mut count, None) };

        // Get `count` amount of viewports.
        let mut out = Vec::with_capacity(count as usize);
        // SAFETY: count contains the amount of triangles and out has enough capacity.
        unsafe { self.0.RSGetViewports(&mut count, Some(out.as_mut_ptr())) };
        // SAFETY: len is set to the amount of triangles.
        unsafe { out.set_len(count as usize) };
        out
    }

    pub(crate) fn rs_set_viewports(&self, viewports: &Vec<D3D11_VIEWPORT>) {
        // SAFETY: viewports is always valid, even when its empty.
        unsafe { self.0.RSSetViewports(Some(viewports.as_slice())) };
    }

    pub(crate) fn om_get_blend_state(
        &self,
        blend_state: Option<&mut Option<ID3D11BlendState>>,
        blend_factor: Option<&mut [f32; 4]>,
        sample_mask: Option<&mut u32>,
    ) {
        // SAFETY: pointers are mapped from references so that they are always valid.
        unsafe {
            self.0.OMGetBlendState(
                blend_state.map(|x| x as _),
                blend_factor,
                sample_mask.map(|x| x as _),
            )
        };
    }

    pub(crate) fn om_get_depth_stencil_state(
        &self,
        depth_stencil_state: Option<&mut Option<ID3D11DepthStencilState>>,
        stencil_ref: Option<&mut u32>,
    ) {
        // SAFETY: pointers are mapped from references so that they are always valid.
        unsafe {
            self.0.OMGetDepthStencilState(
                depth_stencil_state.map(|x| x as _),
                stencil_ref.map(|x| x as _),
            )
        };
    }

    pub(crate) fn om_set_depth_stencil_state(
        &self,
        depth_stencil_state: Option<&ID3D11DepthStencilState>,
        stencil_ref: u32,
    ) {
        // SAFETY: Forced optional reference to ID3D11DepthStencilState is always valid.
        unsafe {
            self.0
                .OMSetDepthStencilState(depth_stencil_state, stencil_ref)
        };
    }

    /// Currently only supports one single ShaderResourceView
    pub(crate) fn ps_get_shader_resources(
        &self,
        startslot: u32,
    ) -> Option<ID3D11ShaderResourceView> {
        let mut out: Option<ID3D11ShaderResourceView> = None;
        unsafe { self.PSGetShaderResources(startslot, Some(std::slice::from_mut(&mut out))) };
        out
    }

    /// Always reads all class instances as well.
    pub(crate) fn ps_get_shader(
        &self,
    ) -> (Option<ID3D11PixelShader>, Vec<Option<ID3D11ClassInstance>>) {
        log(LogLevel::Debug, "ps_get_shader");

        let mut pixel_shader: Option<ID3D11PixelShader> = None;

        let mut count = D3D11_SHADER_MAX_INTERFACES;
        let mut class_instances: Vec<Option<ID3D11ClassInstance>> =
            Vec::with_capacity(count as usize);

        // SAFETY: all values are created locally and out variables.
        unsafe {
            self.0.PSGetShader(
                &mut pixel_shader,
                Some(class_instances.as_mut_ptr()),
                Some(&mut count),
            )
        };
        // SAFETY: PSGetShader sets count to the length of the vector.
        unsafe { class_instances.set_len(count as usize) };

        (pixel_shader, class_instances)
    }

    /// Always reads all class instances as well.
    pub(crate) fn vs_get_shader(
        &self,
    ) -> (Option<ID3D11VertexShader>, Vec<Option<ID3D11ClassInstance>>) {
        let mut vertex_shader: Option<ID3D11VertexShader> = None;

        let mut count = D3D11_SHADER_MAX_INTERFACES;
        let mut class_instances: Vec<Option<ID3D11ClassInstance>> =
            Vec::with_capacity(count as usize);

        // SAFETY: all values are created locally and out variables.
        unsafe {
            self.0.VSGetShader(
                &mut vertex_shader,
                Some(class_instances.as_mut_ptr()),
                Some(&mut count),
            )
        };

        // SAFETY: VSGetShader sets count to the length of the vector.
        unsafe { class_instances.set_len(count as usize) };

        (vertex_shader, class_instances)
    }

    /// Currently only supports one single buffer to read.
    pub(crate) fn vs_get_constant_buffers(&self, start_slot: u32) -> Option<ID3D11Buffer> {
        let mut out: Option<ID3D11Buffer> = None;
        // SAFETY: out is always valid, since it is created locally.
        unsafe {
            self.0
                .VSGetConstantBuffers(start_slot, Some(std::slice::from_mut(&mut out)))
        };
        out
    }

    /// Currently only supports one buffer.
    pub(crate) fn vs_set_constant_buffers(&self, start_slot: u32, buffer: Option<ID3D11Buffer>) {
        // SAFETY: slice created from Option is always valid.
        unsafe {
            self.0
                .VSSetConstantBuffers(start_slot, Some(Some(buffer).as_slice()))
        };
    }

    /// Always reads all class instances as well.
    pub(crate) fn gs_get_shader(
        &self,
    ) -> (
        Option<ID3D11GeometryShader>,
        Vec<Option<ID3D11ClassInstance>>,
    ) {
        let mut geometry_shader: Option<ID3D11GeometryShader> = None;

        let mut count = D3D11_SHADER_MAX_INTERFACES;
        let mut class_instances: Vec<Option<ID3D11ClassInstance>> =
            Vec::with_capacity(count as usize);

        // SAFETY: all values are created locally and out variables.
        unsafe {
            self.0.GSGetShader(
                &mut geometry_shader,
                Some(class_instances.as_mut_ptr()),
                Some(&mut count),
            )
        };

        // SAFETY: values are returned from GSGetShader above.
        unsafe {
            class_instances.set_len(count as usize);
        }

        (geometry_shader, class_instances)
    }

    pub(crate) fn gs_set_shader(
        &self,
        shader: Option<&ID3D11GeometryShader>,
        class_instances: &Vec<Option<ID3D11ClassInstance>>,
    ) {
        let class_instances = if class_instances.is_empty() {
            None
        } else {
            Some(class_instances.as_slice())
        };

        // SAFETY: slice created from Vec is always valid.
        unsafe { self.0.GSSetShader(shader, class_instances) };
    }

    /// Always reads all the values.
    pub(crate) fn ia_get_index_buffer(&self) -> (Option<ID3D11Buffer>, DXGI_FORMAT, u32) {
        let mut index_buffer: Option<ID3D11Buffer> = None;
        let mut format: DXGI_FORMAT = DXGI_FORMAT::default();
        let mut offset: u32 = 0;

        // SAFETY: all variables are valid and created locally.
        unsafe {
            self.0.IAGetIndexBuffer(
                Some(&mut index_buffer),
                Some(&mut format),
                Some(&mut offset),
            )
        };

        (index_buffer, format, offset)
    }

    pub(crate) fn ia_set_index_buffer(
        &self,
        index_buffer: Option<&ID3D11Buffer>,
        format: DXGI_FORMAT,
        offset: u32,
    ) {
        // SAFETY: index_buffer is forced to be a valid Buffer by the parameter.
        unsafe { self.0.IASetIndexBuffer(index_buffer, format, offset) };
    }

    /// Currently only supports one single buffer to read.
    pub(crate) fn ia_get_vertex_buffers(
        &self,
        start_slot: u32,
    ) -> (Option<ID3D11Buffer>, u32, u32) {
        let mut buffer: Option<ID3D11Buffer> = None;
        let mut strides: u32 = 0;
        let mut offsets: u32 = 0;

        // SAFETY: out variables are always valid, since they are created locally.
        unsafe {
            self.0.IAGetVertexBuffers(
                start_slot,
                1,
                Some(&mut buffer),
                Some(&mut strides),
                Some(&mut offsets),
            )
        };

        (buffer, strides, offsets)
    }

    /// Currently only supports setting a single vertex buffer.
    pub(crate) fn ia_set_vertex_buffers(
        &self,
        start_slot: u32,
        buffer: Option<ID3D11Buffer>,
        strides: u32,
        offsets: u32,
    ) {
        // SAFETY: pointers are mapped from references so that they are always valid.
        unsafe {
            self.0
                .IASetVertexBuffers(start_slot, 1, Some(&buffer), Some(&strides), Some(&offsets))
        };
    }

    /// Currently returns the slice of all possible Render Targets, some of them might be None.
    pub(crate) fn om_get_render_targets(
        &self,
    ) -> (
        [Option<ID3D11RenderTargetView>; D3D11_SIMULTANEOUS_RENDER_TARGET_COUNT as usize],
        Option<ID3D11DepthStencilView>,
    ) {
        let mut render_targets: [Option<ID3D11RenderTargetView>;
            D3D11_SIMULTANEOUS_RENDER_TARGET_COUNT as usize] = Default::default();
        let mut depth_stencil: Option<ID3D11DepthStencilView> = None;

        // SAFETY: all values are created locally and out variables.
        unsafe {
            self.0
                .OMGetRenderTargets(Some(&mut render_targets), Some(&mut depth_stencil))
        };

        (render_targets, depth_stencil)
    }
}

impl Deref for DeviceContext {
    type Target = ID3D11DeviceContext;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Will return a null pointer if `orig` is None.
pub(crate) fn convert_cstr_to_pcstr(orig: Option<impl AsRef<CStr>>) -> PCSTR {
    orig.as_ref()
        .map(|s| PCSTR::from_raw(s.as_ref().as_ptr() as *const u8))
        .unwrap_or(PCSTR::null())
}

/// Documentation: https://learn.microsoft.com/en-us/windows/win32/direct3dhlsl/specifying-compiler-targets
#[allow(dead_code)]
#[allow(non_camel_case_types)]
pub(crate) enum ShaderCompilerTargets {
    // Direct3D 11 and 11.1
    cs_5_0, // DirectCompute 5.0
    ds_5_0, // Domain Shader
    gs_5_0, // Geometry Shader
    hs_5_0, // Hull Shader
    ps_5_0, // Pixel Shader
    vs_5_0, // Vertex Shader

    // Direct3D 10.1
    cs_4_1, // DirectCompute 4.1
    gs_4_1, // Geometry Shader
    ps_4_1, // Pixel Shader
    vs_4_1, // Vertex Shader

    // Direct3D 10.0
    cs_4_0, // DirectCompute 4.0
    gs_4_0, // Geometry Shader
    ps_4_0, // Pixel Shader
    vs_4_0, // Vertex Shader

    // Direct3D 9.1 9.2 and 9.3
    ps_4_0_level_9_1, // Pixel shader for 9.1 and 9.2 (similar limits to ps_2_0)
    ps_4_0_level_9_3, // Pixel shader for 9.3 (similar limits to ps_2_x² with additional shader features)
    vs_4_0_level_9_1, // Vertex shader for 9.1 and 9.2 (similar to vs_2_0)
    vs_4_0_level_9_3, // Vertex shader for 9.3 (similar to vs_2_a² with additional shader features and instancing)

    // Legacy Direct3D 9 Shader Model 3.0
    ps_3_0,  // Pixel shader 3.0
    ps_3_sw, // Pixel shader 3.0 (software)
    vs_3_0,  // Vertex shader 3.0
    vs_3_sw, // Vertex shader 3.0 (software)

    // Legacy Direct3D 9 Shader Model 2.0
    ps_2_0,  // Pixel shader 2.0
    ps_2_a,  // Pixel shader 2a
    ps_2_b,  // Pixel shader 2b
    ps_2_sw, // Pixel shader 2.0 (software)
    vs_2_0,  // Vertex shader 2.0
    vs_2_a,  // Vertex shader 2a
    vs_2_sw, // Vertex shader 2.0 (software)

    // Legacy Direct3D 9 Shader Model 1.x
    tx_1_0, // Texture shader profile that legacy D3DX9⁵ functions D3DXCreateTextureShader and D3DXFillTextureTX use
    vs_1_1, // Vertex shader 1.1

    // Legacy Effects
    #[deprecated]
    fx_2_0, // Effects (FX) for Direct3D 9 in D3DX9⁵
    #[deprecated]
    fx_4_0, // Effects (FX) for Direct3D 10.0 in D3DX10⁵
    #[deprecated]
    fx_4_1, // Effects (FX) for Direct3D 10.1 in D3DX10⁵
    #[deprecated]
    fx_5_0, // Effects (FX) for Direct3D 11⁵
}

impl ShaderCompilerTargets {
    fn to_pcstr(&self) -> PCSTR {
        match self {
            Self::cs_5_0 => s!("cs_5_0"),
            Self::ds_5_0 => s!("ds_5_0"),
            Self::gs_5_0 => s!("gs_5_0"),
            Self::hs_5_0 => s!("hs_5_0"),
            Self::ps_5_0 => s!("ps_5_0"),
            Self::vs_5_0 => s!("vs_5_0"),
            Self::cs_4_1 => s!("cs_4_1"),
            Self::gs_4_1 => s!("gs_4_1"),
            Self::ps_4_1 => s!("ps_4_1"),
            Self::vs_4_1 => s!("vs_4_1"),
            Self::cs_4_0 => s!("cs_4_0"),
            Self::gs_4_0 => s!("gs_4_0"),
            Self::ps_4_0 => s!("ps_4_0"),
            Self::vs_4_0 => s!("vs_4_0"),
            Self::ps_4_0_level_9_1 => s!("ps_4_0_level_9_1"),
            Self::ps_4_0_level_9_3 => s!("ps_4_0_level_9_3"),
            Self::vs_4_0_level_9_1 => s!("vs_4_0_level_9_1"),
            Self::vs_4_0_level_9_3 => s!("vs_4_0_level_9_3"),
            Self::ps_3_0 => s!("ps_3_0"),
            Self::ps_3_sw => s!("ps_3_sw"),
            Self::vs_3_0 => s!("vs_3_0"),
            Self::vs_3_sw => s!("vs_3_sw"),
            Self::ps_2_0 => s!("ps_2_0"),
            Self::ps_2_a => s!("ps_2_a"),
            Self::ps_2_b => s!("ps_2_b"),
            Self::ps_2_sw => s!("ps_2_sw"),
            Self::vs_2_0 => s!("vs_2_0"),
            Self::vs_2_a => s!("vs_2_a"),
            Self::vs_2_sw => s!("vs_2_sw"),
            Self::tx_1_0 => s!("tx_1_0"),
            Self::vs_1_1 => s!("vs_1_1"),
            #[allow(deprecated)]
            Self::fx_2_0 => s!("fx_2_0"),
            #[allow(deprecated)]
            Self::fx_4_0 => s!("fx_4_0"),
            #[allow(deprecated)]
            Self::fx_4_1 => s!("fx_4_1"),
            #[allow(deprecated)]
            Self::fx_5_0 => s!("fx_5_0"),
        }
    }
}

pub(crate) fn get_str_from_blob(error_blob: Option<&ID3DBlob>) -> Cow<'_, str> {
    if error_blob.is_none() {
        return "Unknown error".into();
    }

    let error = error_blob.unwrap();

    // SAFETY:
    // - the lifetime of the Cow-String is bound to the lifetime of the error blob.
    // - ptr and len are supplied by `ID3DBlob` and we checked that the blob is valid.
    unsafe {
        let ptr = error.GetBufferPointer();
        let len = error.GetBufferSize();
        String::from_utf8_lossy(std::slice::from_raw_parts(ptr as *const _, len))
    }
}

// TODO: limit access to blob
pub(crate) struct D3DShaderBlob(ID3DBlob);

impl D3DShaderBlob {
    pub(crate) fn as_slice(&self) -> &[u8] {
        // SAFETY:
        // self is always valid if the D3DCompile succeeds and D3DShaderBlob is created.
        // a shader blob is always the compiled shader bytecode, therefore a valid u8 slice.
        unsafe {
            std::slice::from_raw_parts(
                self.0.GetBufferPointer() as *const u8,
                self.0.GetBufferSize(),
            )
        }
    }
}

// data could also be a compiled effect, for now we dont support that.
pub(crate) fn d3d_compile(
    data: &str,
    source_name: Option<impl AsRef<CStr>>,
    defines: Option<&[D3D_SHADER_MACRO]>,
    entry_point: Option<impl AsRef<CStr>>,
    target: ShaderCompilerTargets,
    flags1: u32,
    flags2: u32,
) -> anyhow::Result<D3DShaderBlob> {
    let source_name = convert_cstr_to_pcstr(source_name);
    let defines = defines.map(|d| d.as_ptr());
    let entry_point = convert_cstr_to_pcstr(entry_point);
    let target = target.to_pcstr();

    let mut shader_blob: Option<ID3DBlob> = None;
    let mut error_blob: Option<ID3DBlob> = None;

    // SAFETY:
    // - data is always a valid pointer to a string
    // - source_name is always a valid pointer to a PCSTR or None, and this function accepts a NullPointer as None.
    //   This assumes a nullterminated ascii string, which is enforced by CStr.
    //   See above for conversion.
    // - defines has to be either None or valid slice of D3D_SHADER_MACRO.
    // - includes: Fixed to None, so always safe (Reevaluate when implemented)
    // - entry_point: same as source_name
    // - target: always a valid PCSTR, enforced by ShaderCompilerTargets
    // - ps_blob: always valid, since it is created locally
    // - error_blob: always valid, since it is created locally

    let compile_res = unsafe {
        D3DCompile(
            data.as_ptr() as _,
            data.len(),
            source_name,
            defines,
            None,
            entry_point,
            target,
            flags1,
            flags2,
            &mut shader_blob,
            Some(&mut error_blob),
        )
    };

    compile_res.map_err(|e| {
        anyhow!(
            "ShadersCreate compilation failed: {} - {}",
            e,
            get_str_from_blob(error_blob.as_ref())
        )
    })?;

    let shader_blob = shader_blob
        .ok_or_else(|| anyhow!("ShadersCreate compilation failed: No shader blob returned"))?;

    Ok(D3DShaderBlob(shader_blob))
}
