use crate::d3d11::wrapper::DeviceContext;
use arcdps::UINT;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_SIMULTANEOUS_RENDER_TARGET_COUNT, D3D11_VIEWPORT, ID3D11BlendState, ID3D11Buffer,
    ID3D11ClassInstance, ID3D11DepthStencilState, ID3D11DepthStencilView, ID3D11GeometryShader,
    ID3D11InputLayout, ID3D11PixelShader, ID3D11RasterizerState, ID3D11RenderTargetView,
    ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;

pub(crate) struct StateBackupD3D11<'a> {
    device: &'a DeviceContext,
    state: StateBackupD3D11State,
}

impl<'a> StateBackupD3D11<'a> {
    pub(crate) fn new(ctx: &'a DeviceContext) -> Self {
        Self {
            device: ctx,
            state: StateBackupD3D11State::new(ctx),
        }
    }
}

impl Drop for StateBackupD3D11<'_> {
    fn drop(&mut self) {
        self.state.restore(self.device);
    }
}

#[repr(C)]
#[derive(Default)]
struct StateBackupD3D11State {
    scissor_rects: Vec<RECT>,
    viewports: Vec<D3D11_VIEWPORT>,
    rs: Option<ID3D11RasterizerState>,
    blend_state: Option<ID3D11BlendState>,
    blend_factor: [f32; 4],
    sample_mask: UINT,
    stencil_ref: UINT,
    depth_stencil_state: Option<ID3D11DepthStencilState>,
    ps_shader_resource: Option<ID3D11ShaderResourceView>,
    ps_sampler: Option<ID3D11SamplerState>,
    ps: Option<ID3D11PixelShader>,
    vs: Option<ID3D11VertexShader>,
    gs: Option<ID3D11GeometryShader>,
    ps_instances: Vec<Option<ID3D11ClassInstance>>,
    vs_instances: Vec<Option<ID3D11ClassInstance>>,
    gs_instances: Vec<Option<ID3D11ClassInstance>>,
    primitive_topology: D3D_PRIMITIVE_TOPOLOGY,
    index_buffer: Option<ID3D11Buffer>,
    vertex_buffer: Option<ID3D11Buffer>,
    vs_constant_buffer: Option<ID3D11Buffer>,
    index_buffer_offset: UINT,
    vertex_buffer_stride: UINT,
    vertex_buffer_offset: UINT,
    index_buffer_format: DXGI_FORMAT,
    input_layout: Option<ID3D11InputLayout>,
    render_targets:
        [Option<ID3D11RenderTargetView>; D3D11_SIMULTANEOUS_RENDER_TARGET_COUNT as usize],
    depth_stencil: Option<ID3D11DepthStencilView>,
}

impl StateBackupD3D11State {
    fn new(ctx: &DeviceContext) -> Self {
        let mut this = Self {
            scissor_rects: ctx.rs_get_scissor_rects(),
            viewports: ctx.rs_get_viewports(),
            // SAFETY: I have no idea why this is marked as unsafe by microsoft.
            rs: unsafe { ctx.RSGetState() }.ok(),
            ps_shader_resource: ctx.ps_get_shader_resources(0),
            ps_sampler: ctx.ps_get_samplers(),
            vs_constant_buffer: ctx.vs_get_constant_buffers(0),
            // SAFETY: i have no idea why this is marked as unsafe by microsoft
            primitive_topology: unsafe { ctx.IAGetPrimitiveTopology() },
            // SAFETY: I have no idea why this is marked as unsafe by microsoft.
            input_layout: unsafe { ctx.IAGetInputLayout() }.ok(),
            ..Default::default()
        };

        ctx.om_get_blend_state(
            Some(&mut this.blend_state),
            Some(&mut this.blend_factor),
            Some(&mut this.sample_mask),
        );
        ctx.om_get_depth_stencil_state(
            Some(&mut this.depth_stencil_state),
            Some(&mut this.stencil_ref),
        );
        (this.ps, this.ps_instances) = ctx.ps_get_shader();
        (this.vs, this.vs_instances) = ctx.vs_get_shader();
        (this.gs, this.gs_instances) = ctx.gs_get_shader();

        (
            this.index_buffer,
            this.index_buffer_format,
            this.index_buffer_offset,
        ) = ctx.ia_get_index_buffer();
        (
            this.vertex_buffer,
            this.vertex_buffer_stride,
            this.vertex_buffer_offset,
        ) = ctx.ia_get_vertex_buffers(0);

        (this.render_targets, this.depth_stencil) = ctx.om_get_render_targets();

        this
    }

    /// This will invalidate this State. Only call this within Drop!
    /// Invalidate in the means, that some of the Options will be set to None.
    pub fn restore(&mut self, ctx: &DeviceContext) {
        ctx.rs_set_scissor_rects(&self.scissor_rects);
        ctx.rs_set_viewports(&self.viewports);
        if let Some(rs) = &self.rs {
            // SAFETY: rs is a valid rasterizerState.
            unsafe { ctx.RSSetState(rs) };
        }
        ctx.om_set_blend_state(
            self.blend_state.as_ref(),
            Some(&self.blend_factor),
            self.sample_mask,
        );
        ctx.om_set_depth_stencil_state(self.depth_stencil_state.as_ref(), self.stencil_ref);
        ctx.ps_set_shader_resources(0, self.ps_shader_resource.take());
        ctx.ps_set_samplers(0, self.ps_sampler.take());
        ctx.ps_set_shader(self.ps.as_ref(), self.ps_instances.as_ref());
        ctx.vs_set_shader(self.vs.as_ref(), self.vs_instances.as_ref());
        ctx.vs_set_constant_buffers(0, self.vs_constant_buffer.take());
        ctx.gs_set_shader(self.gs.as_ref(), self.gs_instances.as_ref());
        // SAFETY: i have no idea why this is marked as unsafe by microsoft
        unsafe { ctx.IASetPrimitiveTopology(self.primitive_topology) };

        ctx.ia_set_index_buffer(
            self.index_buffer.as_ref(),
            self.index_buffer_format,
            self.index_buffer_offset,
        );
        ctx.ia_set_vertex_buffers(
            0,
            self.vertex_buffer.take(),
            self.vertex_buffer_stride,
            self.vertex_buffer_offset,
        );

        // SAFETY: I have no idea why this is marked as unsafe by microsoft.
        unsafe { ctx.IASetInputLayout(self.input_layout.as_ref()) };

        ctx.om_set_render_targets(self.render_targets.as_ref(), self.depth_stencil.as_ref());
    }
}
