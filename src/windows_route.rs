use std::{
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::PathBuf,
};
use windows::Win32::{
    Media::Audio::{
        DEVICE_STATE_ACTIVE, ERole, IMMDeviceEnumerator, MMDeviceEnumerator, eCommunications,
        eConsole, eMultimedia, eRender,
    },
    Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW},
    System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
};
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, PCWSTR, interface};

use crate::{
    audio::{ComApartment, output_id},
    routing::{Backend, Fault, Journal, Role, Route, Store},
};

const POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

// The Windows 11 global setter is undocumented. Keep the ABI isolated to the tested
// IPolicyConfigWin7 IID and the single callable slot, as identified by EarTrumpet.
#[interface("F8679F50-850A-41CF-9C72-430F290290C8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn unused_1(&self) -> HRESULT;
    unsafe fn unused_2(&self) -> HRESULT;
    unsafe fn unused_3(&self) -> HRESULT;
    unsafe fn unused_4(&self) -> HRESULT;
    unsafe fn unused_5(&self) -> HRESULT;
    unsafe fn unused_6(&self) -> HRESULT;
    unsafe fn unused_7(&self) -> HRESULT;
    unsafe fn unused_8(&self) -> HRESULT;
    unsafe fn unused_9(&self) -> HRESULT;
    unsafe fn unused_10(&self) -> HRESULT;
    unsafe fn set_default_endpoint(&self, endpoint: PCWSTR, role: ERole) -> HRESULT;
}

pub struct WindowsRoute;

impl Backend for WindowsRoute {
    fn read(&mut self) -> Result<Route, Fault> {
        with_enumerator(|enumerator| {
            let mut endpoints = [String::new(), String::new(), String::new()];
            for (endpoint, role) in endpoints.iter_mut().zip(Role::ALL) {
                // All COM objects are confined to the worker thread and its current apartment.
                let device =
                    unsafe { enumerator.GetDefaultAudioEndpoint(eRender, native_role(role)) }?;
                *endpoint = output_id(&device)?;
            }
            Ok(Route(endpoints))
        })
        .map_err(|_| Fault::Audio)
    }

    fn check(&mut self, endpoint: &str) -> Result<(), Fault> {
        with_enumerator(|enumerator| {
            let device = unsafe { enumerator.GetDevice(&HSTRING::from(endpoint)) }?;
            Ok(unsafe { device.GetState() }? == DEVICE_STATE_ACTIVE)
        })
        .ok()
        .filter(|active| *active)
        .map(|_| ())
        .ok_or(Fault::Unavailable)
    }

    fn write(&mut self, role: Role, endpoint: &str) -> Result<(), Fault> {
        let _apartment = ComApartment::enter().map_err(|_| Fault::Audio)?;
        let policy: IPolicyConfig =
            unsafe { CoCreateInstance(&POLICY_CONFIG_CLIENT, None, CLSCTX_INPROC_SERVER) }
                .map_err(|_| Fault::Audio)?;
        let endpoint = HSTRING::from(endpoint);
        // HSTRING remains valid throughout the call. Only this verified vtable slot is used.
        unsafe { policy.set_default_endpoint(PCWSTR(endpoint.as_ptr()), native_role(role)) }
            .ok()
            .map_err(|_| Fault::Audio)
    }
}

fn with_enumerator<T>(
    f: impl FnOnce(IMMDeviceEnumerator) -> windows::core::Result<T>,
) -> windows::core::Result<T> {
    let _apartment = ComApartment::enter()?;
    let enumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER) }?;
    f(enumerator)
}

fn native_role(role: Role) -> ERole {
    match role {
        Role::Console => eConsole,
        Role::Multimedia => eMultimedia,
        Role::Communications => eCommunications,
    }
}

pub struct DiskJournal {
    path: PathBuf,
    _lock: File,
}

impl DiskJournal {
    pub fn open() -> Result<(Self, Option<Journal>), Fault> {
        let directory = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(Fault::Storage)?)
            .join("Aeziol")
            .join("Rust");
        fs::create_dir_all(&directory).map_err(|_| Fault::Storage)?;
        // A second instance must never overwrite or restore this routing transaction.
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(directory.join("route.lock"))
            .map_err(|_| Fault::Storage)?;
        let path = directory.join("route.json");
        let journal = match File::open(&path) {
            Ok(file) => {
                let mut bytes = Vec::new();
                file.take(48 * 1024 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| Fault::Storage)?;
                let journal: Journal =
                    serde_json::from_slice(&bytes).map_err(|_| Fault::Storage)?;
                if bytes.len() > 48 * 1024 || !journal.is_valid() {
                    return Err(Fault::Storage);
                }
                Some(journal)
            }
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(_) => return Err(Fault::Storage),
        };
        Ok((Self { path, _lock: lock }, journal))
    }
}

impl Store for DiskJournal {
    fn save(&mut self, journal: &Journal) -> Result<(), Fault> {
        let temp = self.path.with_extension("tmp");
        let bytes = serde_json::to_vec(journal).map_err(|_| Fault::Storage)?;
        {
            let mut file = File::create(&temp).map_err(|_| Fault::Storage)?;
            file.write_all(&bytes).map_err(|_| Fault::Storage)?;
            file.sync_all().map_err(|_| Fault::Storage)?;
        }
        let wide = |path: &std::path::Path| {
            path.as_os_str()
                .encode_wide()
                .chain([0])
                .collect::<Vec<_>>()
        };
        let from = wide(&temp);
        let to = wide(&self.path);
        // Same directory and volume; replace the complete, flushed file in a single rename.
        unsafe {
            MoveFileExW(
                PCWSTR(from.as_ptr()),
                PCWSTR(to.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        }
        .map_err(|_| Fault::Storage)
    }

    fn remove(&mut self) -> Result<(), Fault> {
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(_) => Err(Fault::Storage),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "read-only probe; requires a Windows audio session"]
    fn windows_exposes_the_policy_interface_and_three_defaults() {
        let _apartment = ComApartment::enter().expect("COM apartment");
        let _: IPolicyConfig =
            unsafe { CoCreateInstance(&POLICY_CONFIG_CLIENT, None, CLSCTX_INPROC_SERVER) }
                .expect("Windows audio policy interface");
        let route = WindowsRoute
            .read()
            .expect("read-only Core Audio default routes");
        assert!(route.0.iter().all(|endpoint| !endpoint.is_empty()));
    }
}
