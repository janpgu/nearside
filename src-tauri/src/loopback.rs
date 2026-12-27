//! Windows process loopback. Never fall back to endpoint or microphone capture.
use crate::Controller;
use std::{
    mem::ManuallyDrop,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};
use tauri::State;
use tokio::sync::{Mutex as AsyncMutex, mpsc as queue};
use windows::{
    Win32::{
        Media::Audio::*,
        System::{
            Com::{StructuredStorage::*, *},
            Variant::VT_BLOB,
        },
    },
    core::{HRESULT, Interface, Ref, Result, implement},
};

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Ready(mpsc::SyncSender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.try_send(());
        Ok(())
    }
}

fn activate(pid: u32) -> Result<IAudioClient> {
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    // VT_BLOB borrows stack data here. Never PropVariantClear this variant.
    let variant = ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: size_of_val(&params) as u32,
                        pBlobData: std::ptr::from_mut(&mut params).cast(),
                    },
                },
                ..Default::default()
            }),
        },
    });
    let (tx, rx) = mpsc::sync_channel(1);
    let ready: IActivateAudioInterfaceCompletionHandler = Ready(tx).into();
    unsafe {
        let op = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*variant),
            &ready,
        )?;
        rx.recv_timeout(Duration::from_secs(3))
            .map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_ABORT))?;
        let mut status = HRESULT::default();
        let mut interface = None;
        op.GetActivateResult(&mut status, &mut interface)?;
        status.ok()?;
        interface
            .ok_or(windows::Win32::Foundation::E_NOINTERFACE)?
            .cast()
    }
}

fn pump(pid: u32, tx: queue::Sender<Vec<u8>>) -> Result<()> {
    let client = activate(pid)?;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 2,
        nSamplesPerSec: 44100,
        nAvgBytesPerSec: 176400,
        nBlockAlign: 4,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            0,
            0,
            &format,
            None,
        )?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        while !tx.is_closed() {
            thread::sleep(Duration::from_millis(10));
            let mut chunk = Vec::new();
            while capture.GetNextPacketSize()? > 0 && chunk.len() < 44100 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let len = frames as usize * 4;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    chunk.resize(chunk.len() + len, 0);
                } else {
                    chunk.extend_from_slice(std::slice::from_raw_parts(data, len));
                }
                capture.ReleaseBuffer(frames)?;
            }
            // Bound queued samples if the WebView stalls. Never replay a backlog.
            if tx.try_send(chunk).is_err() {
                break;
            }
        }
        client.Stop()
    }
}

struct Session {
    id: String,
    stream: u64,
    pid: u32,
    data: Arc<AsyncMutex<queue::Receiver<Vec<u8>>>>,
}
#[derive(Default)]
pub struct Audio(Mutex<Option<Session>>);

impl Audio {
    pub fn start(&self, id: String, stream: u64, pid: u32) {
        let (tx, rx) = queue::channel(24);
        *self.0.lock().unwrap() = Some(Session {
            id,
            stream,
            pid,
            data: Arc::new(AsyncMutex::new(rx)),
        });
        thread::spawn(move || {
            if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok() {
                let _ = pump(pid, tx);
                unsafe { CoUninitialize() };
            }
        });
    }
    pub fn stop(&self, id: &str) {
        self.0.lock().unwrap().take_if(|s| s.id == id);
    }
}

#[tauri::command]
pub async fn audio_chunk(
    sound: State<'_, Audio>,
    controller: State<'_, Controller>,
    id: String,
) -> std::result::Result<tauri::ipc::Response, &'static str> {
    let (stream, pid, data) = {
        let state = sound.0.lock().unwrap();
        let active = state
            .as_ref()
            .filter(|s| s.id == id)
            .ok_or("Audio recording ended.")?;
        (active.stream, active.pid, active.data.clone())
    };
    let chunk = data
        .try_lock()
        .map_err(|_| "Audio reader busy.")?
        .recv()
        .await
        .ok_or("Cannot capture mirror audio. Try recording without audio.")?;
    if controller.audio_source(stream) != Some(pid)
        || !sound.0.lock().unwrap().as_ref().is_some_and(|s| s.id == id)
    {
        return Err("Audio recording ended.");
    }
    Ok(tauri::ipc::Response::new(chunk))
}
