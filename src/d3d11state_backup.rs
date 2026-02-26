use arcdps::UINT;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_SIMULTANEOUS_RENDER_TARGET_COUNT, D3D11_VIEWPORT,
    D3D11_VIEWPORT_AND_SCISSORRECT_OBJECT_COUNT_PER_PIPELINE, ID3D11BlendState, ID3D11Buffer,
    ID3D11ClassInstance, ID3D11DepthStencilState, ID3D11DepthStencilView, ID3D11DeviceContext,
    ID3D11GeometryShader, ID3D11InputLayout, ID3D11PixelShader, ID3D11RasterizerState,
    ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;

#[repr(C)]
pub(crate) struct StateBackupD3D11 {
    scissor_rects_count: UINT,
    viewports_count: UINT,
    scissor_rects: [RECT; D3D11_VIEWPORT_AND_SCISSORRECT_OBJECT_COUNT_PER_PIPELINE as usize],
    viewports: [D3D11_VIEWPORT; D3D11_VIEWPORT_AND_SCISSORRECT_OBJECT_COUNT_PER_PIPELINE as usize],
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
    ps_instances_count: UINT,
    vs_instances_count: UINT,
    gs_instances_count: UINT,
    ps_instances: [Option<ID3D11ClassInstance>; 256],
    vs_instances: [Option<ID3D11ClassInstance>; 256],
    gs_instances: [Option<ID3D11ClassInstance>; 256], // 256 is max according to PSSetShader documentation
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

impl Default for StateBackupD3D11 {
    fn default() -> Self {
        let ps_instances: [Option<ID3D11ClassInstance>; 256] = [const { None }; 256];
        let vs_instances: [Option<ID3D11ClassInstance>; 256] = [const { None }; 256];
        let gs_instances: [Option<ID3D11ClassInstance>; 256] = [const { None }; 256];

        Self {
            scissor_rects_count: Default::default(),
            viewports_count: Default::default(),
            scissor_rects: Default::default(),
            viewports: Default::default(),
            rs: Default::default(),
            blend_state: Default::default(),
            blend_factor: Default::default(),
            sample_mask: Default::default(),
            stencil_ref: Default::default(),
            depth_stencil_state: Default::default(),
            ps_shader_resource: Default::default(),
            ps_sampler: Default::default(),
            ps: Default::default(),
            vs: Default::default(),
            gs: Default::default(),
            ps_instances_count: 256,
            vs_instances_count: 256,
            gs_instances_count: 256,
            ps_instances,
            vs_instances,
            gs_instances,
            primitive_topology: Default::default(),
            index_buffer: Default::default(),
            vertex_buffer: Default::default(),
            vs_constant_buffer: Default::default(),
            index_buffer_offset: Default::default(),
            vertex_buffer_stride: Default::default(),
            vertex_buffer_offset: Default::default(),
            index_buffer_format: Default::default(),
            input_layout: Default::default(),
            render_targets: Default::default(),
            depth_stencil: Default::default(),
        }
    }
}

impl StateBackupD3D11 {
    pub fn new(ctx: &ID3D11DeviceContext) -> Self {
        unsafe {
            let mut this = Self::default();

            this.scissor_rects_count = D3D11_VIEWPORT_AND_SCISSORRECT_OBJECT_COUNT_PER_PIPELINE;
            this.viewports_count = D3D11_VIEWPORT_AND_SCISSORRECT_OBJECT_COUNT_PER_PIPELINE;
            ctx.RSGetScissorRects(
                &mut this.scissor_rects_count,
                Some(this.scissor_rects.as_mut_ptr()),
            );
            ctx.RSGetViewports(&mut this.viewports_count, Some(this.viewports.as_mut_ptr()));
            this.rs = ctx.RSGetState().ok();
            ctx.OMGetBlendState(
                Some(&mut this.blend_state),
                Some(&mut this.blend_factor),
                Some(&mut this.sample_mask),
            );
            ctx.OMGetDepthStencilState(
                Some(&mut this.depth_stencil_state),
                Some(&mut this.stencil_ref),
            );
            ctx.PSGetShaderResources(0, Some(std::slice::from_mut(&mut this.ps_shader_resource)));
            ctx.PSGetSamplers(0, Some(std::slice::from_mut(&mut this.ps_sampler)));
            ctx.PSGetShader(
                &mut this.ps,
                Some(this.ps_instances.as_mut_ptr()),
                Some(&mut this.ps_instances_count),
            );
            ctx.VSGetShader(
                &mut this.vs,
                Some(this.vs_instances.as_mut_ptr()),
                Some(&mut this.vs_instances_count),
            );
            ctx.VSGetConstantBuffers(0, Some(std::slice::from_mut(&mut this.vs_constant_buffer)));
            ctx.GSGetShader(
                &mut this.gs,
                Some(this.gs_instances.as_mut_ptr()),
                Some(&mut this.gs_instances_count),
            );

            this.primitive_topology = ctx.IAGetPrimitiveTopology();
            ctx.IAGetIndexBuffer(
                Some(&mut this.index_buffer),
                Some(&mut this.index_buffer_format),
                Some(&mut this.index_buffer_offset),
            );
            ctx.IAGetVertexBuffers(
                0,
                1,
                Some(&mut this.vertex_buffer),
                Some(&mut this.vertex_buffer_stride),
                Some(&mut this.vertex_buffer_offset),
            );
            this.input_layout = ctx.IAGetInputLayout().ok();

            ctx.OMGetRenderTargets(
                Some(&mut this.render_targets),
                Some(&mut this.depth_stencil),
            );

            this
        }
    }

    pub fn restore(self, ctx: &ID3D11DeviceContext) {
        unsafe {
            ctx.RSSetScissorRects(Some(&self.scissor_rects));
            ctx.RSSetViewports(Some(&self.viewports[..self.viewports_count as usize]));
            if let Some(rs) = &self.rs {
                ctx.RSSetState(rs);
            }
            ctx.OMSetBlendState(
                self.blend_state.as_ref(),
                Some(&self.blend_factor),
                self.sample_mask,
            );
            ctx.OMSetDepthStencilState(self.depth_stencil_state.as_ref(), self.stencil_ref);
            ctx.PSSetShaderResources(0, Some(Some(self.ps_shader_resource).as_slice()));
            ctx.PSSetSamplers(0, Some(Some(self.ps_sampler).as_slice()));
            ctx.PSSetShader(
                self.ps.as_ref(),
                Some(&self.ps_instances[..self.ps_instances_count as usize]),
            );
            ctx.VSSetShader(
                self.vs.as_ref(),
                Some(&self.vs_instances[..self.vs_instances_count as usize]),
            );
            ctx.VSSetConstantBuffers(0, Some(Some(self.vs_constant_buffer).as_slice()));
            ctx.GSSetShader(
                self.gs.as_ref(),
                Some(&self.gs_instances[..self.gs_instances_count as usize]),
            );
            ctx.IASetPrimitiveTopology(self.primitive_topology);
            ctx.IASetIndexBuffer(
                self.index_buffer.as_ref(),
                self.index_buffer_format,
                self.index_buffer_offset,
            );
            ctx.IASetVertexBuffers(
                0,
                1,
                Some(&self.vertex_buffer),
                Some(&self.vertex_buffer_stride),
                Some(&self.vertex_buffer_offset),
            );
            ctx.IASetInputLayout(self.input_layout.as_ref());
            ctx.OMSetRenderTargets(Some(&self.render_targets), self.depth_stencil.as_ref());
        }
    }
}
