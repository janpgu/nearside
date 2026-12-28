//! Windows process loopback. Never fall back to endpoint or microphone capture.
use crate::Controller;
use nearside::pcm::{self, AudioError, FRAME, SAMPLE_RATE};
use std::{
    mem::{self, ManuallyDrop},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};
use tauri::State;
use tokio::sync::Mutex as AsyncMutex;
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
    let mut params = Box::new(AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    });
    // VT_BLOB borrows `params` here. Never PropVariantClear this variant.
    let variant = Box::new(ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: size_of_val(&*params) as u32,
                        pBlobData: std::ptr::from_mut(&mut *params).cast(),
                    },
                },
                ..Default::default()
            }),
        },
    }));
    let (tx, rx) = mpsc::sync_channel(1);
    let ready: IActivateAudioInterfaceCompletionHandler = Ready(tx).into();
    // SAFETY: The variant holds the blob type that process loopback expects.
    // It and `params` are freed only after completion, and leaked on timeout
    // because the pending operation may still read them. The out pointers are
    // live locals, and COM is initialized on this thread.
    unsafe {
        let op = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&**variant),
            &ready,
        )?;
        if rx.recv_timeout(Duration::from_secs(3)).is_err() {
            mem::forget((params, variant));
            return Err(windows::Win32::Foundation::E_ABORT.into());
        }
        let mut status = HRESULT::default();
        let mut interface = None;
        op.GetActivateResult(&mut status, &mut interface)?;
        status.ok()?;
        interface
            .ok_or(windows::Win32::Foundation::E_NOINTERFACE)?
            .cast()
    }
}

fn pump(pid: u32, tx: pcm::Writer) -> Result<()> {
    let client = activate(pid)?;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 2,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * FRAME as u32,
        nBlockAlign: FRAME as u16,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    // SAFETY: COM stays initialized on this thread until pump returns, after
    // these interfaces are dropped. `format` outlives Initialize, which copies
    // it, and the GetBuffer out pointers are live locals.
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
        loop {
            thread::sleep(Duration::from_millis(10));
            let mut chunk = Vec::new();
            while capture.GetNextPacketSize()? > 0 && chunk.len() < 44100 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let len = frames as usize * FRAME;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    chunk.resize(chunk.len() + len, 0);
                } else {
                    // SAFETY: A successful GetBuffer lends `frames` frames of
                    // the format above at `data` until ReleaseBuffer below.
                    chunk.extend_from_slice(std::slice::from_raw_parts(data, len));
                }
                capture.ReleaseBuffer(frames)?;
            }
            if !tx.push(&chunk) {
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
    data: Arc<AsyncMutex<pcm::Reader>>,
}
#[derive(Default)]
pub struct Audio(Mutex<Option<Session>>);

impl Audio {
    pub fn start(&self, id: String, stream: u64, pid: u32) {
        let (tx, rx) = pcm::channel();
        *self.0.lock().unwrap() = Some(Session {
            id,
            stream,
            pid,
            data: Arc::new(AsyncMutex::new(rx)),
        });
        thread::spawn(move || {
            // SAFETY: This new thread has no other apartment. Success is paired
            // with the CoUninitialize below.
            if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok() {
                let _ = pump(pid, tx);
                // SAFETY: Balances the successful CoInitializeEx on this
                // thread. pump has dropped every COM interface it created.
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
) -> std::result::Result<tauri::ipc::Response, AudioError> {
    let (stream, pid, data) = {
        let state = sound.0.lock().unwrap();
        let active = state
            .as_ref()
            .filter(|s| s.id == id)
            .ok_or(AudioError::Ended)?;
        (active.stream, active.pid, active.data.clone())
    };
    let chunk = data
        .try_lock()
        .map_err(|_| AudioError::Failed("Audio reader busy."))?
        .next()
        .await
        .ok_or(AudioError::Failed(
            "Cannot capture mirror audio. Try recording without audio.",
        ))?;
    if controller.audio_source(stream) != Some(pid)
        || !sound.0.lock().unwrap().as_ref().is_some_and(|s| s.id == id)
    {
        return Err(AudioError::Ended);
    }
    Ok(tauri::ipc::Response::new(chunk))
}
