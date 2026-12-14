//! Narrow PulseAudio ABI for the Mint capture/cue worker. All handles stay on that worker.
//! Timing follows pulse/stream.c::calc_time, without the UI-oriented time interpolator.
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io;
use std::ptr::{null, null_mut};

pub(super) const BYTES_PER_SECOND: i128 = 32_000;
type Handle = *mut c_void;
#[repr(C)]
struct SampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}
#[repr(C)]
struct BufferAttr {
    maxlength: u32,
    tlength: u32,
    prebuf: u32,
    minreq: u32,
    fragsize: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct TimingInfo {
    timestamp: libc::timeval,
    synchronized_clocks: c_int,
    sink_usec: u64,
    source_usec: u64,
    transport_usec: u64,
    playing: c_int,
    write_index_corrupt: c_int,
    write_index: i64,
    read_index_corrupt: c_int,
    read_index: i64,
    configured_sink_usec: u64,
    configured_source_usec: u64,
    since_underrun: i64,
}
// Mint ships the versioned runtime with PipeWire/Pulse; no development symlink is required.
#[link(name = "libpulse.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn pa_mainloop_new() -> Handle;
    fn pa_mainloop_free(p: Handle);
    fn pa_mainloop_get_api(p: Handle) -> Handle;
    fn pa_mainloop_iterate(p: Handle, block: c_int, retval: *mut c_int) -> c_int;
    fn pa_context_new(api: Handle, name: *const c_char) -> Handle;
    fn pa_context_connect(p: Handle, server: *const c_char, flags: u32, spawn: Handle) -> c_int;
    fn pa_context_get_state(p: Handle) -> c_int;
    fn pa_context_errno(p: Handle) -> c_int;
    fn pa_strerror(error: c_int) -> *const c_char;
    fn pa_context_disconnect(p: Handle);
    fn pa_context_unref(p: Handle);
    fn pa_stream_new(
        c: Handle,
        name: *const c_char,
        spec: *const SampleSpec,
        map: Handle,
    ) -> Handle;
    fn pa_stream_connect_record(
        s: Handle,
        dev: *const c_char,
        attr: *const BufferAttr,
        flags: u32,
    ) -> c_int;
    fn pa_stream_connect_playback(
        s: Handle,
        dev: *const c_char,
        attr: *const BufferAttr,
        flags: u32,
        volume: Handle,
        sync: Handle,
    ) -> c_int;
    fn pa_stream_get_state(s: Handle) -> c_int;
    fn pa_stream_get_device_name(s: Handle) -> *const c_char;
    fn pa_stream_is_suspended(s: Handle) -> c_int;
    fn pa_stream_peek(s: Handle, data: *mut *const c_void, len: *mut usize) -> c_int;
    fn pa_stream_drop(s: Handle) -> c_int;
    fn pa_stream_writable_size(s: Handle) -> usize;
    fn pa_stream_write(
        s: Handle,
        data: *const c_void,
        len: usize,
        free: Option<unsafe extern "C" fn(Handle)>,
        offset: i64,
        seek: c_int,
    ) -> c_int;
    fn pa_stream_get_timing_info(s: Handle) -> *const TimingInfo;
    fn pa_stream_update_timing_info(
        s: Handle,
        cb: Option<unsafe extern "C" fn(Handle, c_int, Handle)>,
        userdata: Handle,
    ) -> Handle;
    fn pa_stream_get_underflow_index(s: Handle) -> i64;
    fn pa_operation_get_state(op: Handle) -> c_int;
    fn pa_operation_unref(op: Handle);
    fn pa_stream_disconnect(s: Handle) -> c_int;
    fn pa_stream_unref(s: Handle);
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Timing {
    pub stamp: i128,
    pub position: i128,
}
impl Timing {
    pub fn byte_at(self, stamp: i128) -> i128 {
        self.position + (stamp - self.stamp) * BYTES_PER_SECOND / 1_000_000
    }
    pub fn last_sample_end_at(self, stamp: i128) -> i128 {
        let numerator = self.position * 1_000_000 + (stamp - self.stamp) * BYTES_PER_SECOND;
        (numerator.div_euclid(2_000_000) + i128::from(numerator.rem_euclid(2_000_000) != 0)) * 2
    }
    pub fn time_at(self, byte: i128) -> i128 {
        self.stamp + (byte - self.position) * 1_000_000 / BYTES_PER_SECOND
    }
}

pub(super) struct Audio {
    mainloop: Handle,
    context: Handle,
    record: Handle,
    cue: Handle,
    updates: [Handle; 2],
    input: CString,
    output: CString,
    pub written: usize,
}
impl Audio {
    pub fn new(input: &str, output: &str) -> io::Result<Self> {
        let input = device(input)?;
        let output = device(output)?;
        // SAFETY: allocation and all subsequent access occur exclusively on this worker.
        unsafe {
            let mut audio = Self {
                mainloop: null_mut(),
                context: null_mut(),
                record: null_mut(),
                cue: null_mut(),
                updates: [null_mut(); 2],
                input,
                output,
                written: 0,
            };
            audio.mainloop = pa_mainloop_new();
            if audio.mainloop.is_null() {
                return Err(io::Error::other("Audio mainloop unavailable"));
            }
            audio.context = pa_context_new(
                pa_mainloop_get_api(audio.mainloop),
                c"dope-agent-ptt".as_ptr(),
            );
            if audio.context.is_null() {
                return Err(io::Error::other("Audio context unavailable"));
            }
            // NOAUTOSPAWN: do not start or change the owner's audio service.
            audio.check(pa_context_connect(audio.context, null(), 1, null_mut()))?;
            Ok(audio)
        }
    }
    fn check(&self, result: c_int) -> io::Result<()> {
        if result >= 0 {
            return Ok(());
        }
        // SAFETY: context is live; pa_strerror returns a static nul-terminated string.
        let message = unsafe { CStr::from_ptr(pa_strerror(pa_context_errno(self.context))) }
            .to_string_lossy();
        Err(io::Error::other(format!("Audio stream: {message}")))
    }
    pub fn tick(&mut self) -> io::Result<()> {
        // SAFETY: all pointers are owned here; iterate is nonblocking and no Rust callbacks run.
        unsafe {
            self.check(pa_mainloop_iterate(self.mainloop, 0, null_mut()))?;
            match pa_context_get_state(self.context) {
                5 | 6 => return Err(io::Error::other("Audio server disconnected")),
                4 if self.record.is_null() => {
                    let spec = SampleSpec {
                        format: 3,
                        rate: 16_000,
                        channels: 1,
                    }; // S16LE
                    self.record =
                        pa_stream_new(self.context, c"push-to-talk".as_ptr(), &spec, null_mut());
                    self.cue = pa_stream_new(
                        self.context,
                        c"push-to-talk-start".as_ptr(),
                        &spec,
                        null_mut(),
                    );
                    if self.record.is_null() || self.cue.is_null() {
                        return Err(io::Error::other("Audio stream unavailable"));
                    }
                    let attr = BufferAttr {
                        maxlength: 64_000,
                        tlength: 3_200,
                        prebuf: 640,
                        minreq: 640,
                        fragsize: 640,
                    };
                    // DONT_MOVE | ADJUST_LATENCY: a lost selected device must not silently switch.
                    self.check(pa_stream_connect_record(
                        self.record,
                        self.input.as_ptr(),
                        &attr,
                        0x2200,
                    ))?;
                    self.check(pa_stream_connect_playback(
                        self.cue,
                        self.output.as_ptr(),
                        &attr,
                        0x2200,
                        null_mut(),
                        null_mut(),
                    ))?;
                }
                _ => {}
            }
            for (index, stream) in [self.record, self.cue].into_iter().enumerate() {
                if stream.is_null() {
                    continue;
                }
                match pa_stream_get_state(stream) {
                    3 | 4 => return Err(io::Error::other("Audio device failed or disconnected")),
                    2 => {
                        if pa_stream_is_suspended(stream) != 0 {
                            return Err(io::Error::other("Audio device suspended"));
                        }
                        let selected = if index == 0 {
                            &self.input
                        } else {
                            &self.output
                        };
                        if !selected.as_bytes().starts_with(b"@DEFAULT_") {
                            let actual = pa_stream_get_device_name(stream);
                            if actual.is_null() || CStr::from_ptr(actual) != selected.as_c_str() {
                                return Err(io::Error::other(
                                    "Selected audio device is unavailable",
                                ));
                            }
                        }
                        let op = self.updates[index];
                        if op.is_null() || pa_operation_get_state(op) != 0 {
                            if !op.is_null() {
                                pa_operation_unref(op);
                            }
                            self.updates[index] =
                                pa_stream_update_timing_info(stream, None, null_mut());
                            if self.updates[index].is_null() {
                                return Err(io::Error::other("Audio timing unavailable"));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
    pub fn read(&self, pcm: &mut Vec<u8>, limit: usize) -> io::Result<()> {
        // SAFETY: peek's borrowed bytes remain valid until drop; copied before that call.
        unsafe {
            if self.record.is_null() || pa_stream_get_state(self.record) != 2 {
                return Ok(());
            }
            loop {
                let mut data = null();
                let mut len = 0;
                self.check(pa_stream_peek(self.record, &mut data, &mut len))?;
                if len == 0 {
                    return Ok(());
                }
                if data.is_null() || !len.is_multiple_of(2) {
                    return Err(io::Error::other("Microphone audio gap"));
                }
                if pcm.len().saturating_add(len) > limit {
                    return Err(io::Error::other("Microphone buffer limit exceeded"));
                }
                pcm.extend_from_slice(std::slice::from_raw_parts(data.cast::<u8>(), len));
                self.check(pa_stream_drop(self.record))?;
            }
        }
    }
    pub fn feed_cue(&mut self) -> io::Result<()> {
        // SAFETY: stream is checked ready; write copies bytes because free_cb is null.
        unsafe {
            if self.cue.is_null() || pa_stream_get_state(self.cue) != 2 {
                return Ok(());
            }
            if pa_stream_get_underflow_index(self.cue) > 0 {
                return Err(io::Error::other("Start cue underrun"));
            }
            let size = pa_stream_writable_size(self.cue);
            if size == usize::MAX {
                return Err(io::Error::other("Start cue unavailable"));
            }
            let len = size.min(3_200) & !1;
            let pcm: Vec<u8> = (self.written / 2..(self.written + len) / 2)
                .flat_map(|i| {
                    let sample = (2_000.0
                        * (std::f64::consts::TAU * 800.0 * i as f64 / 16_000.0).sin())
                        as i16;
                    sample.to_le_bytes()
                })
                .collect();
            if len != 0 {
                self.check(pa_stream_write(
                    self.cue,
                    pcm.as_ptr().cast(),
                    len,
                    None,
                    0,
                    0,
                ))?;
                self.written += len;
            }
        }
        Ok(())
    }
    pub fn timing(&self, recording: bool) -> Option<Timing> {
        // SAFETY: timing is copied while the worker exclusively owns the non-threaded mainloop.
        unsafe {
            let stream = if recording { self.record } else { self.cue };
            if stream.is_null() || pa_stream_get_state(stream) != 2 {
                return None;
            }
            let info = pa_stream_get_timing_info(stream);
            if info.is_null() {
                return None;
            }
            let info = *info;
            if info.write_index_corrupt != 0
                || info.read_index_corrupt != 0
                || (!recording && info.playing == 0)
            {
                return None;
            }
            let stamp =
                i128::from(info.timestamp.tv_sec) * 1_000_000 + i128::from(info.timestamp.tv_usec);
            let position = if recording {
                i128::from(info.write_index)
                    + (i128::from(info.source_usec) + i128::from(info.transport_usec)
                        - i128::from(info.sink_usec))
                        * BYTES_PER_SECOND
                        / 1_000_000
            } else {
                i128::from(info.read_index)
                    + (i128::from(info.transport_usec) - i128::from(info.sink_usec))
                        * BYTES_PER_SECOND
                        / 1_000_000
            };
            Some(Timing { stamp, position })
        }
    }
}
fn device(name: &str) -> io::Result<CString> {
    CString::new(name).map_err(|_| io::Error::other("Invalid audio device name"))
}
impl Drop for Audio {
    fn drop(&mut self) {
        // SAFETY: release operations before their streams, streams before context/mainloop.
        unsafe {
            for op in self.updates {
                if !op.is_null() {
                    pa_operation_unref(op);
                }
            }
            for stream in [self.record, self.cue] {
                if !stream.is_null() {
                    pa_stream_disconnect(stream);
                    pa_stream_unref(stream);
                }
            }
            if !self.context.is_null() {
                pa_context_disconnect(self.context);
                pa_context_unref(self.context);
            }
            if !self.mainloop.is_null() {
                pa_mainloop_free(self.mainloop);
            }
        }
    }
}
