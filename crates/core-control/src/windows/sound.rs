// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Where it plays, how loud, and how loud each program is.

use std::ffi::c_void;
use std::ptr::null;

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AudioSessionStateExpired, DEVICE_STATE_ACTIVE, EDataFlow, ERole, IAudioSessionControl2,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    eCapture, eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::{
    GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, PWSTR, Result, interface,
};

use super::tools::wide;
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

/// Not described by Microsoft, but unchanged since Windows 7: every program
/// that changes the default device uses it. Only the last function is called;
/// the ones before it keep their places.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn mix_format(&self) -> HRESULT;
    unsafe fn device_format(&self) -> HRESULT;
    unsafe fn reset_format(&self) -> HRESULT;
    unsafe fn set_format(&self) -> HRESULT;
    unsafe fn period(&self) -> HRESULT;
    unsafe fn set_period(&self) -> HRESULT;
    unsafe fn share_mode(&self) -> HRESULT;
    unsafe fn set_share_mode(&self) -> HRESULT;
    unsafe fn property(&self) -> HRESULT;
    unsafe fn set_property(&self) -> HRESULT;
    unsafe fn set_default(&self, device: PCWSTR, role: ERole) -> HRESULT;
}
const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

fn said(error: windows::core::Error) -> String {
    error.message()
}

fn all() -> Result<IMMDeviceEnumerator> {
    // SAFETY: called on a thread of our own that keeps COM until it ends.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
    }
}
fn id(device: &IMMDevice) -> Result<String> {
    // SAFETY: the text is copied before it is freed.
    unsafe {
        let text = device.GetId()?;
        let id = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as *const c_void));
        Ok(id)
    }
}
fn name(device: &IMMDevice) -> Result<String> {
    // SAFETY: the store and the value belong to us.
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ)?;
        Ok(store.GetValue(&PKEY_Device_FriendlyName)?.to_string())
    }
}
fn devices(of: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<Vec<(String, String)>> {
    // SAFETY: only counted ones are asked for.
    unsafe {
        let list = of.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        (0..list.GetCount()?)
            .map(|n| {
                let device = list.Item(n)?;
                Ok((id(&device)?, name(&device)?))
            })
            .collect()
    }
}
fn usual(of: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<IMMDevice> {
    // SAFETY: it takes two numbers.
    unsafe { of.GetDefaultAudioEndpoint(flow, eMultimedia) }
}
fn volume(device: &IMMDevice) -> Result<IAudioEndpointVolume> {
    // SAFETY: the type says what is wanted.
    unsafe { device.Activate(CLSCTX_ALL, None) }
}

/// The program, by the name of its file.
fn program(pid: u32) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: the handle is closed and the length is that of the buffer.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let read = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &raw mut length,
        );
        let _ = CloseHandle(process);
        read.ok()?;
    }
    let path = String::from_utf16_lossy(&path[..length as usize]);
    let file = path.rsplit('\\').next()?;
    Some(file.trim_end_matches(".exe").to_owned())
}

/// Every program that has opened the sound: its process and its volume.
fn sessions(device: &IMMDevice) -> Result<Vec<(u32, ISimpleAudioVolume)>> {
    let mut found = Vec::new();
    // SAFETY: only counted ones are asked for.
    unsafe {
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        for n in 0..list.GetCount()? {
            let session = list.GetSession(n)?;
            if session.GetState()? == AudioSessionStateExpired {
                continue;
            }
            let more: IAudioSessionControl2 = session.cast()?;
            // 0 are the sounds of Windows itself.
            let pid = more.GetProcessId().unwrap_or(0);
            found.push((pid, session.cast()?));
        }
    }
    Ok(found)
}

fn percent(of: f32) -> f64 {
    f64::from((of * 100.0).round())
}

pub fn page() -> std::result::Result<Page, String> {
    let of = all().map_err(said)?;
    let mut sections = Vec::new();
    for (flow, key, title) in [(eRender, "out", "Output"), (eCapture, "in", "Microphone")] {
        let Ok(device) = usual(&of, flow) else {
            continue;
        };
        let read = || -> Result<Section> {
            let (now, loud) = (id(&device)?, volume(&device)?);
            // SAFETY: both only read.
            let (level, mute) = unsafe {
                (
                    loud.GetMasterVolumeLevelScalar()?,
                    loud.GetMute()?.as_bool(),
                )
            };
            Ok(Section::new(
                title,
                vec![
                    Row::choice(key, "Device", now, devices(&of, flow)?),
                    Row::slider(
                        format!("{key}-volume"),
                        "Volume",
                        percent(level),
                        [0.0, 100.0, 1.0],
                        " %",
                    ),
                    Row::switch(format!("{key}-mute"), "Mute", mute),
                ],
            ))
        };
        sections.push(read().map_err(said)?);
    }
    if sections.is_empty() {
        return Err("No sound device was found".to_owned());
    }
    let mut seen = std::collections::HashSet::new();
    let programs: Vec<Row> = usual(&of, eRender)
        .and_then(|device| sessions(&device))
        .unwrap_or_default()
        .iter()
        .filter(|(pid, _)| seen.insert(*pid))
        .filter_map(|(pid, loud)| {
            let name = if *pid == 0 {
                "Sounds of Windows".to_owned()
            } else {
                program(*pid)?
            };
            // SAFETY: it only reads.
            let level = unsafe { loud.GetMasterVolume() }.ok()?;
            Some(Row::slider(
                format!("app:{pid}"),
                name,
                percent(level),
                [0.0, 100.0, 1.0],
                " %",
            ))
        })
        .collect();
    if !programs.is_empty() {
        sections.push(Section::new("Programs", programs));
    }
    Ok(Page {
        sections,
        live: false,
    })
}

fn set_default(device: &str) -> Result<()> {
    let device = wide(device);
    // SAFETY: the text outlives the calls; the interface is the one of this class.
    unsafe {
        let policy: IPolicyConfig = CoCreateInstance(&POLICY, None, CLSCTX_ALL)?;
        for role in [eConsole, eMultimedia, eCommunications] {
            policy.set_default(PCWSTR(device.as_ptr()), role).ok()?;
        }
    }
    Ok(())
}

pub fn act(what: &Use) -> Done {
    let of = all().map_err(said)?;
    let level = || what.number().map(|n| (n / 100.0).clamp(0.0, 1.0) as f32);
    if let Some(pid) = what.row.strip_prefix("app:") {
        let pid: u32 = pid.parse().map_err(|_| "That is not there any more")?;
        let level = level()?;
        let device = usual(&of, eRender).map_err(said)?;
        for (_, loud) in sessions(&device)
            .map_err(said)?
            .iter()
            .filter(|s| s.0 == pid)
        {
            // SAFETY: nobody has to know who changed it.
            unsafe { loud.SetMasterVolume(level, null()) }.map_err(said)?;
        }
        return done();
    }
    let (key, part) = what.row.split_once('-').unwrap_or((what.row, ""));
    let flow = match key {
        "out" => eRender,
        "in" => eCapture,
        _ => return unknown(),
    };
    let loud = || usual(&of, flow).and_then(|d| volume(&d)).map_err(said);
    match part {
        "" => set_default(what.value).map_err(said)?,
        // SAFETY: as above.
        "volume" => {
            unsafe { loud()?.SetMasterVolumeLevelScalar(level()?, null()) }.map_err(said)?
        }
        // SAFETY: as above.
        "mute" => unsafe { loud()?.SetMute(what.on(), null()) }.map_err(said)?,
        _ => return unknown(),
    }
    done()
}
