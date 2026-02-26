use crate::{SHARED_BUFFER_SIZE, SHARED_MEMORY_NAME};
use std::ops::Deref;
use std::sync::atomic::AtomicI32;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Memory::{
    FILE_MAP_ALL_ACCESS, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingA,
    UnmapViewOfFile,
};
use windows_core::PCSTR;

#[repr(C)]
pub(crate) struct BlishIPCData {
    pub(crate) handle_version: i32,           // volatile long
    pub(crate) current_handle_idx: AtomicI32, // volatile long
    pub(crate) shared_handles: [HANDLE; SHARED_BUFFER_SIZE],
}

pub(crate) struct BlishIPC {
    handle: HANDLE,
    data: MEMORY_MAPPED_VIEW_ADDRESS,
}

// SAFETY: BlishIPC is safe to send between threads because it only contains a handle and a raw pointer, which are safe to share across threads.
unsafe impl Send for BlishIPC {}
unsafe impl Sync for BlishIPC {}

impl BlishIPC {
    pub(crate) fn new() -> Result<Self, Box<dyn std::error::Error + Send + Sync + 'static>> {
        unsafe {
            let file_handle = OpenFileMappingA(
                FILE_MAP_ALL_ACCESS.0,
                false,
                PCSTR::from_raw(SHARED_MEMORY_NAME.as_ptr() as *const _),
            )
            .map_err(|e| format!("Failed to open shared memory: {}", e))?;

            let memory = MapViewOfFile(
                file_handle,
                FILE_MAP_ALL_ACCESS,
                0,
                0,
                size_of::<BlishIPCData>(),
            );
            Ok(Self {
                handle: file_handle,
                data: memory,
            })
        }
    }
}

impl Deref for BlishIPC {
    type Target = BlishIPCData;

    fn deref(&self) -> &Self::Target {
        unsafe { &*(self.data.Value as *const Self::Target) }
    }
}

impl Drop for BlishIPC {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.data).ok();
            CloseHandle(self.handle).ok();
        }
    }
}
