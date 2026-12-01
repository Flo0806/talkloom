//! A hard-killed recording has intact audio but no length in its header. Copying the stream
//! does not fix that; decoding and re-encoding does, losslessly.

use std::{
    ffi::{CString, c_void},
    path::Path,
};

use libflac_sys as sys;

use super::{Encoder, FlacError};

struct Job<'a> {
    target: &'a Path,
    encoder: Option<Encoder>,
    failed: bool,
}

/// Decodes `source` as far as it is readable and writes a complete file to `target`.
pub fn repair(source: &Path, target: &Path) -> Result<(), FlacError> {
    let fail = || FlacError::Read(source.display().to_string());
    let c_path = source
        .to_str()
        .and_then(|p| CString::new(p).ok())
        .ok_or_else(fail)?;
    let mut job = Job {
        target,
        encoder: None,
        failed: false,
    };

    // SAFETY: `job` outlives the decoder, which is finished and deleted before we return.
    unsafe {
        let decoder = sys::FLAC__stream_decoder_new();
        if decoder.is_null() {
            return Err(fail());
        }
        let status = sys::FLAC__stream_decoder_init_file(
            decoder,
            c_path.as_ptr(),
            Some(on_frame),
            Some(on_metadata),
            Some(on_error),
            (&raw mut job).cast::<c_void>(),
        );
        if status == sys::FLAC__STREAM_DECODER_INIT_STATUS_OK {
            // A truncated last frame ends decoding early; everything before it is kept.
            sys::FLAC__stream_decoder_process_until_end_of_stream(decoder);
            sys::FLAC__stream_decoder_finish(decoder);
        }
        sys::FLAC__stream_decoder_delete(decoder);
    }

    match job.encoder {
        Some(encoder) if !job.failed => encoder.finish(),
        _ => Err(fail()),
    }
}

unsafe extern "C" fn on_metadata(
    _decoder: *const sys::FLAC__StreamDecoder,
    metadata: *const sys::FLAC__StreamMetadata,
    data: *mut c_void,
) {
    let (job, metadata) = unsafe { (&mut *data.cast::<Job>(), &*metadata) };
    if metadata.type_ != sys::FLAC__METADATA_TYPE_STREAMINFO {
        return;
    }
    let info = unsafe { metadata.data.stream_info };
    match Encoder::create(
        job.target,
        info.sample_rate,
        info.channels,
        info.bits_per_sample,
    ) {
        Ok(encoder) => job.encoder = Some(encoder),
        Err(_) => job.failed = true,
    }
}

unsafe extern "C" fn on_frame(
    _decoder: *const sys::FLAC__StreamDecoder,
    frame: *const sys::FLAC__Frame,
    buffer: *const *const i32,
    data: *mut c_void,
) -> sys::FLAC__StreamDecoderWriteStatus {
    let (job, frame) = unsafe { (&mut *data.cast::<Job>(), &*frame) };
    let written = match job.encoder.as_mut() {
        Some(encoder) => unsafe { encoder.write_planar(buffer, frame.header.blocksize) }.is_ok(),
        None => false,
    };
    if written {
        sys::FLAC__STREAM_DECODER_WRITE_STATUS_CONTINUE
    } else {
        job.failed = true;
        sys::FLAC__STREAM_DECODER_WRITE_STATUS_ABORT
    }
}

unsafe extern "C" fn on_error(
    _decoder: *const sys::FLAC__StreamDecoder,
    _status: sys::FLAC__StreamDecoderErrorStatus,
    _data: *mut c_void,
) {
    // Lost sync or a bad CRC at the cut-off end of the file: the decoder skips it.
}
