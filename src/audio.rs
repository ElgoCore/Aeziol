use windows::Win32::{
    Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
    Foundation::{ERROR_NOT_FOUND, RPC_E_CHANGED_MODE},
    Media::Audio::{
        AUDCLNT_E_DEVICE_INVALIDATED, DEVICE_STATE_ACTIVE, IMMDevice, IMMDeviceEnumerator,
        MMDeviceEnumerator, eMultimedia, eRender,
    },
    System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize, STGM_READ,
        StructuredStorage::{PropVariantClear, PropVariantToStringAlloc},
    },
};
use windows::core::{HRESULT, PWSTR, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub id: String,
    pub name: String,
}

pub struct Inventory {
    pub outputs: Vec<Output>,
    pub default: Option<Output>,
}

pub fn read_inventory() -> Result<Inventory> {
    let _apartment = ComApartment::enter()?;
    // The local apartment stays initialized until all interfaces below have been released.
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER) }?;
    // eRender limits both queries to playback devices.
    let devices = unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }?;
    let count = unsafe { devices.GetCount() }?;
    let mut outputs = Vec::with_capacity(count as usize);

    for index in 0..count {
        match unsafe { devices.Item(index) }.and_then(|device| read_output(&device)) {
            Ok(output) => outputs.push(output),
            Err(error) if device_disappeared(error.code()) => {}
            Err(error) => return Err(error),
        }
    }

    label_duplicate_outputs(&mut outputs);

    let default = match unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) } {
        Ok(device) => {
            let id = output_id(&device)?;
            let output = outputs.iter().find(|output| output.id == id).cloned();
            Some(output.unwrap_or_else(|| Output {
                id,
                name: output_name(&device),
            }))
        }
        // A successful query for the list does not guarantee a current default.
        Err(error) if error.code() == HRESULT::from_win32(ERROR_NOT_FOUND.0) => None,
        Err(error) => return Err(error),
    };

    Ok(Inventory { outputs, default })
}

fn label_duplicate_outputs(outputs: &mut [Output]) {
    outputs.sort_unstable_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    if !outputs.windows(2).any(|pair| pair[0].name == pair[1].name) {
        return;
    }
    let mut reserved: std::collections::HashSet<_> =
        outputs.iter().map(|output| output.name.clone()).collect();
    for group in outputs
        .chunk_by_mut(|a, b| a.name == b.name)
        .filter(|group| group.len() > 1)
    {
        let name = group[0].name.clone();
        let mut number = 1;
        for output in group {
            loop {
                let label = format!("{name} · sortie {number}");
                number += 1;
                if reserved.insert(label.clone()) {
                    output.name = label;
                    break;
                }
            }
        }
    }
}

fn device_disappeared(code: HRESULT) -> bool {
    code == HRESULT::from_win32(ERROR_NOT_FOUND.0) || code == AUDCLNT_E_DEVICE_INVALIDATED
}

fn read_output(device: &IMMDevice) -> Result<Output> {
    Ok(Output {
        id: output_id(device)?,
        name: output_name(device),
    })
}

pub fn output_id(device: &IMMDevice) -> Result<String> {
    // GetId returns a NUL-terminated string owned by the caller on success.
    unsafe { take_com_string(device.GetId()?) }
}

fn output_name(device: &IMMDevice) -> String {
    fn friendly_name(device: &IMMDevice) -> Result<String> {
        // Both property APIs run in the current apartment. Clear the initialized PROPVARIANT
        // even if converting its contents fails.
        unsafe {
            let store = device.OpenPropertyStore(STGM_READ)?;
            let mut value = store.GetValue(&PKEY_Device_FriendlyName)?;
            let text = PropVariantToStringAlloc(&value).and_then(|text| take_com_string(text));
            PropVariantClear(&mut value)?;
            text
        }
    }

    friendly_name(device)
        .ok()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "Sortie audio sans nom".into())
}

/// The pointer must be null or a NUL-terminated COM task allocation owned by the caller.
unsafe fn take_com_string(value: PWSTR) -> Result<String> {
    if value.is_null() {
        return Err(windows::core::Error::from_hresult(
            windows::Win32::Foundation::E_POINTER,
        ));
    }
    // Convert before freeing, including when conversion returns an error.
    let text = unsafe { value.to_string() };
    unsafe { CoTaskMemFree(Some(value.0.cast())) };
    Ok(text?)
}

pub struct ComApartment {
    initialized_here: bool,
}

impl ComApartment {
    pub fn enter() -> Result<Self> {
        let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if result == RPC_E_CHANGED_MODE {
            // A reused pool thread already has an apartment. COM can be used there without
            // changing its model or balancing somebody else's initialization.
            return Ok(Self {
                initialized_here: false,
            });
        }
        result.ok()?;
        Ok(Self {
            initialized_here: true,
        })
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.initialized_here {
            unsafe { CoUninitialize() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn gives_distinct_labels_to_homonyms_independently_of_enumeration_order() {
        let a = Output {
            id: "a".into(),
            name: "Casque".into(),
        };
        let b = Output {
            id: "b".into(),
            name: "Casque".into(),
        };
        let c = Output {
            id: "c".into(),
            name: "Casque · sortie 1".into(),
        };
        let mut forward = vec![a.clone(), b.clone(), c.clone()];
        let mut reverse = vec![c, b, a];
        label_duplicate_outputs(&mut forward);
        label_duplicate_outputs(&mut reverse);
        assert_eq!(forward, reverse);
        let unique: HashSet<_> = forward.iter().map(|output| &output.name).collect();
        assert_eq!(unique.len(), forward.len());
    }

    #[test]
    #[ignore = "requires a Windows audio session"]
    fn reads_the_windows_playback_inventory() {
        let inventory = read_inventory().expect("Core Audio inventory");
        let ids: HashSet<_> = inventory.outputs.iter().map(|output| &output.id).collect();
        assert_eq!(ids.len(), inventory.outputs.len());
        assert!(
            inventory
                .outputs
                .iter()
                .all(|output| !output.name.is_empty())
        );
        if let Some(default) = inventory.default {
            assert!(!default.id.is_empty());
            assert!(!default.name.is_empty());
        }
    }
}
