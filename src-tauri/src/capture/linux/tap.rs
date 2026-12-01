//! A tap is our own capture stream. We link source ports to it ourselves, so it never
//! autoconnects and WirePlumber never moves it to a fallback.

use crossbeam_channel::Sender;
use pipewire::{
    self as pw,
    core::CoreRc,
    properties::properties,
    spa::{
        self,
        param::audio::{AudioFormat, AudioInfoRaw},
        pod::{Object, Pod, Value, serialize::PodSerializer},
        utils::{Direction, SpaTypes},
    },
    stream::{StreamFlags, StreamListener, StreamRc},
};

use crate::capture::{CHANNELS, CaptureEvent, SAMPLE_RATE, TapId};

pub struct Tap {
    pub stream: StreamRc,
    _listener: StreamListener<()>,
}

impl Tap {
    pub fn new(core: &CoreRc, id: TapId, events: Sender<CaptureEvent>) -> Result<Self, pw::Error> {
        let name = format!("talkloom-tap-{id}");
        let props = properties! {
            *pw::keys::MEDIA_TYPE => "Audio",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Production",
            *pw::keys::APP_NAME => "Talkloom",
            *pw::keys::NODE_NAME => name.as_str(),
            *pw::keys::NODE_DESCRIPTION => "Talkloom",
            "node.autoconnect" => "false",
            "node.dont-reconnect" => "true",
            "node.dont-fallback" => "true",
            // Keeps time running while a source is paused, so per-source tracks stay aligned.
            "node.always-process" => "true",
        };
        let stream = StreamRc::new(core.clone(), &name, props)?;

        let listener = stream
            .add_local_listener::<()>()
            .process(move |stream, _| {
                let Some(mut buffer) = stream.dequeue_buffer() else {
                    return;
                };
                let Some(data) = buffer.datas_mut().first_mut() else {
                    return;
                };
                let (offset, size) = (data.chunk().offset() as usize, data.chunk().size() as usize);
                let Some(bytes) = data.data() else { return };
                let Some(bytes) = bytes.get(offset..offset + size) else {
                    return;
                };
                let samples = bytes
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect();
                // The engine may already be gone during shutdown; nothing to do then.
                let _ = events.send(CaptureEvent::Audio { tap: id, samples });
            })
            .register()?;

        let format = format_pod();
        let mut params = [Pod::from_bytes(&format).expect("valid format pod")];
        stream.connect(
            Direction::Input,
            None,
            StreamFlags::MAP_BUFFERS,
            &mut params,
        )?;

        Ok(Self {
            stream,
            _listener: listener,
        })
    }

    /// PipeWire's id of our node, once the server announced it.
    pub fn node_id(&self) -> Option<u32> {
        Some(self.stream.node_id()).filter(|&id| id != spa::sys::SPA_ID_INVALID)
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        let _ = self.stream.disconnect();
    }
}

fn format_pod() -> Vec<u8> {
    let mut info = AudioInfoRaw::new();
    info.set_format(AudioFormat::F32LE);
    info.set_rate(SAMPLE_RATE);
    info.set_channels(CHANNELS);
    let mut position = [0; spa::sys::SPA_AUDIO_MAX_CHANNELS as usize];
    position[0] = spa::sys::SPA_AUDIO_CHANNEL_FL;
    position[1] = spa::sys::SPA_AUDIO_CHANNEL_FR;
    info.set_position(position);

    let object = Object {
        type_: SpaTypes::ObjectParamFormat.as_raw(),
        id: spa::param::ParamType::EnumFormat.as_raw(),
        properties: info.into(),
    };
    PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &Value::Object(object))
        .expect("serializing a fixed format cannot fail")
        .0
        .into_inner()
}
