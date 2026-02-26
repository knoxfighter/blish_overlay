use std::ffi::c_void;
use crate::{init, post_buffer_resize, pre_buffer_resize, present, release};
use std::os::windows::raw::HANDLE;
use gw2load::{log, register_callback, CallbackPoint, LogLevel, RawPresentCallback, RawRegisterCallbackFunc, RawResizeBuffersCallback};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11DeviceContext};
use windows::Win32::Graphics::Dxgi::IDXGISwapChain;
use log::error;
use windows_core::Interface;

gw2load::on_load!(on_load);
unsafe extern "C-unwind" fn on_load(
    gw2load_handle: *const (),
    swap_chain: *const (),
    device: *const (),
    context: *const (),
) -> bool {
    let handle = gw2load_handle as HANDLE;
    let swap_chain = swap_chain as *mut c_void;
    let swap_chain = IDXGISwapChain::from_raw(swap_chain);
    let swap_chain = Some(&swap_chain);
    let device = device as *mut c_void;
    let device = ID3D11Device::from_raw(device);
    let context = context as *mut c_void;
    let context = ID3D11DeviceContext::from_raw(context);

    if let Err(err) = init(swap_chain, device, context) {
        log(LogLevel::Err, &format!("Failed to initialize DX11 backend: {}", err));
        error!("Failed to initialize DX11 backend: {}", err);
        tracing::error!("Failed to initialize DX11 backend: {}", err);
        return false;
    }
    register_callback(present as RawPresentCallback, CallbackPoint::BeforeCall, 0);
    register_callback(post_buffer_resize as RawResizeBuffersCallback, CallbackPoint::AfterCall, 0);
    register_callback(pre_buffer_resize as RawResizeBuffersCallback, CallbackPoint::BeforeCall, 0);

    true
}

gw2load::on_close!(on_close);
unsafe extern "C-unwind" fn on_close() {
    release()
}

// gw2load::on_addon_version_outdated!(version_outdated);
// unsafe extern "C-unwind" fn version_outdated(version: Version) -> Version {
//     version
// }

// gw2load::update_check!(update_check);
// unsafe extern "C-unwind" fn update_check(_: *const (), update_callback: RawUpdateCallback) {
//     if super::update_available().is_some() {
//         if let Some(data) = super::download_update() {
//             (update_callback)(data.as_ptr(), data.len() as _, false);
//         }
//     }
// }
