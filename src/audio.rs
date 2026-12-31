//! Query the current default endpoints for each command, including after hot-plug.
use anyhow::Result;
use windows::Win32::{
    Media::Audio::{Endpoints::IAudioEndpointVolume, *},
    System::Com::*,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Levels {
    pub volume: Option<u8>,
    pub speaker: Option<bool>,
    pub mic: Option<bool>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Read,
    Volume(u8),
    Speaker,
    Microphone,
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub fn apply(request: Request) -> Result<Levels> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _com = Apartment;
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
        let endpoint = |flow| -> windows::core::Result<IAudioEndpointVolume> {
            devices
                .GetDefaultAudioEndpoint(flow, eConsole)?
                .Activate(CLSCTX_ALL, None)
        };
        let output = endpoint(eRender);
        let microphone = endpoint(eCapture);
        match request {
            Request::Read => {}
            Request::Volume(n) => output
                .as_ref()
                .map_err(Clone::clone)?
                .SetMasterVolumeLevelScalar(f32::from(n.min(100)) / 100., std::ptr::null())?,
            Request::Speaker | Request::Microphone => {
                let ep = if request == Request::Speaker {
                    &output
                } else {
                    &microphone
                };
                let ep = ep.as_ref().map_err(Clone::clone)?;
                ep.SetMute(!ep.GetMute()?.as_bool(), std::ptr::null())?;
            }
        }
        let volume = output
            .as_ref()
            .ok()
            .and_then(|ep| ep.GetMasterVolumeLevelScalar().ok())
            .map(|x| (x * 100.).round() as u8);
        let muted = |ep: windows::core::Result<IAudioEndpointVolume>| {
            ep.ok().and_then(|e| e.GetMute().ok()).map(|b| b.as_bool())
        };
        Ok(Levels {
            volume,
            speaker: muted(output),
            mic: muted(microphone),
        })
    }
}
