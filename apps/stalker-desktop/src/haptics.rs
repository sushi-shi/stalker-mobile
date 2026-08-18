//! The desktop's vibration endpoint.
//!
//! The recovered request is `AudioManager.vibrate(millis)` -- MIDP's
//! `Display.vibrate(int)`, a duration and nothing else: no intensity, no
//! waveform, no repeat. Linux's evdev force-feedback interface is the closest
//! thing a desktop has, and its `FF_RUMBLE` effect takes exactly a duration
//! (`replay.length`) plus motor magnitudes. This module drives a real one when
//! the machine has one and the user may open it, and otherwise refuses the
//! request *visibly* -- counted, with the reason kept -- rather than silently.
//!
//! Nothing here invents a policy the original does not have. Both motors run
//! at full magnitude for exactly the requested milliseconds, because a
//! `Display.vibrate` call carries no other information to honor.
//!
//! Almost every desktop refuses: `/dev/input/event*` is `root:input` and a
//! normal login is not in `input`, so the honest outcome is
//! "permission denied" rather than a pulse. That refusal is the point --
//! it is reported, not hidden, and the counters stay truthful either way.
//!
//! `STALKER_VIBRATION_DEVICE` pins one event node instead of probing, for a
//! machine with several.

/// A resolved vibration endpoint: either an open device, or the reason there
/// is none.
///
/// The evdev implementation below is Linux-only, and this is deliberately the
/// only thing the rest of the host sees. On any other platform the endpoint
/// resolves to a refusal naming the reason, which is exactly the same shape a
/// Linux machine without a rumble motor produces.
pub struct Vibrator {
    device: Option<platform::Device>,
    endpoint: String,
    refusal: Option<String>,
}

impl Vibrator {
    /// Finds a device, or records why there is not one.
    ///
    /// Probing never fails and never blocks: every error becomes the refusal.
    pub fn open() -> Self {
        match platform::open() {
            Ok((device, endpoint)) => Self {
                device: Some(device),
                endpoint,
                refusal: None,
            },
            Err(refusal) => Self {
                device: None,
                endpoint: "none".to_owned(),
                refusal: Some(refusal),
            },
        }
    }

    /// What this endpoint is, in words, for the status line and the report.
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// Why the endpoint cannot vibrate, when it cannot.
    pub fn refusal(&self) -> Option<&str> {
        self.refusal.as_deref()
    }

    /// Runs one recovered `Display.vibrate(millis)`.
    ///
    /// The duration is the effect's own `replay.length`, so the kernel stops
    /// the motors; nothing here sleeps or schedules.
    pub fn play(&mut self, millis: u32) -> Result<(), String> {
        match self.device.as_mut() {
            Some(device) => device.play(millis),
            None => Err(self
                .refusal
                .clone()
                .unwrap_or_else(|| "no device".to_owned())),
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    /// No endpoint exists off Linux; the type is here so the facade compiles.
    pub struct Device;

    impl Device {
        pub fn play(&mut self, _millis: u32) -> Result<(), String> {
            Err("only Linux evdev force feedback is implemented".to_owned())
        }
    }

    pub fn open() -> Result<(Device, String), String> {
        Err("only Linux evdev force feedback is implemented".to_owned())
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::ffi::CString;
    use std::os::fd::{AsRawFd, OwnedFd};

    /// `linux/input-event-codes.h`.
    const EV_FF: u16 = 0x15;
    /// `FF_RUMBLE` in the force-feedback effect space.
    const FF_RUMBLE: u16 = 0x50;
    /// `ff_effect.type` for a rumble effect.
    const FF_RUMBLE_TYPE: u16 = FF_RUMBLE;

    /// `_IOC` assembly for the two ioctls this module issues.
    const IOC_READ: u64 = 2;
    const IOC_WRITE: u64 = 1;
    const IOC_DIRSHIFT: u64 = 30;
    const IOC_SIZESHIFT: u64 = 16;
    const IOC_TYPESHIFT: u64 = 8;

    const fn ioc(direction: u64, kind: u64, number: u64, size: u64) -> u64 {
        (direction << IOC_DIRSHIFT) | (size << IOC_SIZESHIFT) | (kind << IOC_TYPESHIFT) | number
    }

    /// `EVIOCGBIT(EV_FF, len)`: the device's supported force-feedback effects.
    pub(super) fn eviocgbit_ff(length: u64) -> u64 {
        ioc(IOC_READ, b'E' as u64, 0x20 + u64::from(EV_FF), length)
    }

    /// `EVIOCSFF`: upload (or, with a live id, replace) one effect.
    pub(super) fn eviocsff() -> u64 {
        ioc(
            IOC_WRITE,
            b'E' as u64,
            0x80,
            std::mem::size_of::<FfEffect>() as u64,
        )
    }

    /// `struct ff_replay`.
    #[repr(C)]
    #[derive(Debug, Clone, Copy, Default)]
    pub(super) struct FfReplay {
        length: u16,
        delay: u16,
    }

    /// `struct ff_trigger`.
    #[repr(C)]
    #[derive(Debug, Clone, Copy, Default)]
    pub(super) struct FfTrigger {
        button: u16,
        interval: u16,
    }

    /// `struct ff_rumble_effect`.
    #[repr(C)]
    #[derive(Debug, Clone, Copy, Default)]
    pub(super) struct FfRumbleEffect {
        strong_magnitude: u16,
        weak_magnitude: u16,
    }

    /// `struct ff_effect` with the rumble arm of its union.
    ///
    /// Two pieces of C layout have to be reproduced by hand, and getting either
    /// wrong is silent: `EVIOCSFF`'s request number encodes
    /// `sizeof(struct ff_effect)`, so a structure of the wrong length is rejected
    /// as an unknown ioctl, and a union at the wrong offset is simply misread.
    ///
    /// * The union's widest arm (`ff_periodic_effect`) ends in a user pointer,
    ///   so the union is **8-byte aligned**. The five leading fields occupy 14
    ///   bytes, so the union starts at 16, not 14 -- hence `union_alignment`.
    /// * That alignment also pads the whole structure to 48 bytes, which
    ///   `tail_padding` supplies. `repr(align(8))` states the alignment itself,
    ///   which two `u16`-aligned fields would otherwise not imply.
    #[repr(C, align(8))]
    #[derive(Debug, Clone, Copy, Default)]
    pub(super) struct FfEffect {
        kind: u16,
        id: i16,
        direction: u16,
        trigger: FfTrigger,
        replay: FfReplay,
        /// The two bytes between `replay` and the 8-byte-aligned union.
        union_alignment: [u8; 2],
        pub(super) rumble: FfRumbleEffect,
        /// The rest of the union, which a rumble effect does not use.
        tail_padding: [u8; 28],
    }

    /// `struct input_event` on a 64-bit kernel ABI.
    #[repr(C)]
    #[derive(Debug, Clone, Copy, Default)]
    pub(super) struct InputEvent {
        seconds: libc::time_t,
        microseconds: libc::suseconds_t,
        kind: u16,
        code: u16,
        pub(super) value: i32,
    }

    /// An open, rumble-capable evdev node.
    pub struct Device {
        path: String,
        file: OwnedFd,
        /// The effect slot the kernel handed back, reused for every later request
        /// so a long session cannot exhaust the device's slots.
        effect_id: i16,
    }

    /// Finds a rumble-capable device and names it, or explains why there is none.
    ///
    /// `STALKER_VIBRATION_DEVICE` pins one event node instead of probing, for a
    /// machine with several.
    pub fn open() -> Result<(Device, String), String> {
        if let Ok(pinned) = std::env::var("STALKER_VIBRATION_DEVICE") {
            return match open_path(&pinned) {
                Ok(device) => {
                    let endpoint = endpoint_of(&device);
                    Ok((device, endpoint))
                }
                Err(error) => Err(format!("STALKER_VIBRATION_DEVICE={pinned}: {error}")),
            };
        }
        let entries =
            std::fs::read_dir("/dev/input").map_err(|error| format!("/dev/input: {error}"))?;
        let mut candidates: Vec<String> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("event"))
            })
            .filter_map(|path| path.to_str().map(ToOwned::to_owned))
            .collect();
        candidates.sort();
        if candidates.is_empty() {
            return Err("no /dev/input/event* nodes exist".to_owned());
        }
        let mut last = String::from("no /dev/input/event* node supports FF_RUMBLE");
        for path in candidates {
            match open_path(&path) {
                Ok(device) => {
                    let endpoint = endpoint_of(&device);
                    return Ok((device, endpoint));
                }
                Err(error) => {
                    // A permission error is the one worth reporting: it is the
                    // difference between "this machine cannot rumble" and "this
                    // login may not ask it to".
                    if error.contains("Permission denied") {
                        last = format!("{path}: {error}");
                    }
                }
            }
        }
        Err(last)
    }

    fn endpoint_of(device: &Device) -> String {
        format!("{} (evdev FF_RUMBLE)", device.path)
    }

    fn open_path(path: &str) -> Result<Device, String> {
        let name = CString::new(path).map_err(|error| error.to_string())?;
        // SAFETY: `name` is a valid NUL-terminated path for the duration of the
        // call, and the returned descriptor is immediately owned.
        let raw = unsafe { libc::open(name.as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) };
        if raw < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        // SAFETY: `raw` is a fresh, exclusively owned descriptor.
        let file = unsafe { <OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(raw) };
        let mut effects = [0u8; (FF_RUMBLE as usize / 8) + 1];
        // SAFETY: the buffer outlives the call and its length is the size the
        // request number encodes.
        let read = unsafe {
            libc::ioctl(
                file.as_raw_fd(),
                eviocgbit_ff(effects.len() as u64),
                effects.as_mut_ptr(),
            )
        };
        if read < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let byte = usize::from(FF_RUMBLE) / 8;
        let bit = u32::from(FF_RUMBLE) % 8;
        if effects.get(byte).copied().unwrap_or(0) & (1 << bit) == 0 {
            return Err("no FF_RUMBLE effect".to_owned());
        }
        Ok(Device {
            path: path.to_owned(),
            file,
            effect_id: -1,
        })
    }

    impl Device {
        pub fn play(&mut self, millis: u32) -> Result<(), String> {
            let mut effect = FfEffect {
                kind: FF_RUMBLE_TYPE,
                id: self.effect_id,
                direction: 0,
                trigger: FfTrigger::default(),
                replay: FfReplay {
                    // `Display.vibrate` carries only a duration, and evdev's is a
                    // u16 of milliseconds. The recovered call asks for 100.
                    length: millis.min(u32::from(u16::MAX)) as u16,
                    delay: 0,
                },
                rumble: FfRumbleEffect {
                    strong_magnitude: u16::MAX,
                    weak_magnitude: u16::MAX,
                },
                union_alignment: [0; 2],
                tail_padding: [0; 28],
            };
            // SAFETY: `effect` is a correctly laid out `struct ff_effect` and the
            // descriptor is an open evdev node.
            let uploaded = unsafe {
                libc::ioctl(
                    self.file.as_raw_fd(),
                    eviocsff(),
                    std::ptr::addr_of_mut!(effect),
                )
            };
            if uploaded < 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            self.effect_id = effect.id;
            let event = InputEvent {
                seconds: 0,
                microseconds: 0,
                kind: EV_FF,
                code: effect.id as u16,
                value: 1,
            };
            // SAFETY: writing exactly one `struct input_event` from a live local.
            let written = unsafe {
                libc::write(
                    self.file.as_raw_fd(),
                    std::ptr::addr_of!(event).cast(),
                    std::mem::size_of::<InputEvent>(),
                )
            };
            if written != std::mem::size_of::<InputEvent>() as isize {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(())
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod abi_tests {
    use super::platform::*;

    /// `EVIOCSFF` encodes `sizeof(struct ff_effect)` in its request number, so
    /// a structure of the wrong length is rejected by the kernel as an unknown
    /// ioctl, and a union at the wrong offset is simply misread. Both were
    /// checked against `linux/input.h`; pin them rather than rediscover them
    /// on a machine that actually has a motor.
    #[test]
    fn the_force_feedback_structures_match_the_kernel_abi() {
        assert_eq!(std::mem::size_of::<FfReplay>(), 4);
        assert_eq!(std::mem::size_of::<FfTrigger>(), 4);
        assert_eq!(std::mem::size_of::<FfRumbleEffect>(), 4);
        // 2 + 2 + 2 (type, id, direction) + 4 (trigger) + 4 (replay) = 14,
        // padded to the union's 8-byte alignment at 16, then the union's own
        // 32 bytes.
        assert_eq!(std::mem::size_of::<FfEffect>(), 48);
        assert_eq!(std::mem::align_of::<FfEffect>(), 8);
        assert_eq!(std::mem::offset_of!(FfEffect, rumble), 16);
        // `struct input_event` on the 64-bit kernel ABI: two 8-byte time
        // fields, two `u16`s, then the `i32` value at offset 20.
        assert_eq!(std::mem::size_of::<InputEvent>(), 24);
        assert_eq!(std::mem::offset_of!(InputEvent, value), 20);
        // The two request numbers, as `linux/input.h` computes them.
        assert_eq!(eviocsff(), 0x4030_4580);
        assert_eq!(eviocgbit_ff(9), 0x8009_4535);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Probing answers with either a device or a reason, never with silence.
    #[test]
    fn probing_always_produces_an_endpoint_or_a_reason() {
        let vibrator = Vibrator::open();
        match vibrator.refusal() {
            None => assert!(
                vibrator.endpoint().starts_with("/dev/input/"),
                "a working endpoint names its device: {}",
                vibrator.endpoint()
            ),
            Some(reason) => {
                assert!(!reason.is_empty(), "a refusal must say why");
                assert_eq!(vibrator.endpoint(), "none");
            }
        }
    }

    /// A pinned path that cannot be opened is a *reported* refusal naming the
    /// path, not a fallback to probing and not a panic.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_pinned_device_that_cannot_be_opened_is_reported() {
        // The env var is process-global; keep this the only test that sets it.
        std::env::set_var(
            "STALKER_VIBRATION_DEVICE",
            "/dev/input/event-does-not-exist",
        );
        let mut vibrator = Vibrator::open();
        std::env::remove_var("STALKER_VIBRATION_DEVICE");
        let reason = vibrator
            .refusal()
            .expect("a missing pinned device is a refusal")
            .to_owned();
        assert!(
            reason.contains("event-does-not-exist"),
            "the refusal must name the path it tried: {reason}"
        );
        assert_eq!(vibrator.endpoint(), "none");
        // And a request against it fails with that same reason rather than
        // reporting a phantom pulse.
        assert_eq!(vibrator.play(100), Err(reason));
    }
}
