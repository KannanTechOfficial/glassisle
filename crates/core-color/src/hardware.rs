// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The screens and the graphics driver, behind a trait: the tests of the
//! engine use a fake, so they never touch the real picture.

use core_system::displays::Display;

use crate::grade::Ramp;

/// One setting of the driver, in the driver's own numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Control {
    pub current: i32,
    pub default: i32,
    pub min: i32,
    pub max: i32,
}

/// What the driver offers for one monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Driver {
    pub vibrance: Option<Control>,
    pub hue: Option<Control>,
}

pub trait Hardware: Send {
    fn displays(&mut self) -> Vec<Display>;
    fn read_ramp(&mut self, device: &str) -> Result<Ramp, String>;
    fn write_ramp(&mut self, device: &str, ramp: &Ramp) -> Result<(), String>;
    /// `Err` says why this monitor has no vibrance and hue.
    fn read_driver(&mut self, display: &Display) -> Result<Driver, String>;
    fn write_vibrance(&mut self, display: &Display, value: i32) -> Result<(), String>;
    fn write_hue(&mut self, display: &Display, value: i32) -> Result<(), String>;
}

/// The real ones.
#[derive(Debug, Default)]
pub struct System;

#[cfg(windows)]
mod imp {
    use super::{Display, Driver, Hardware, Ramp, System};
    use crate::{amd, nvidia};
    use windows_sys::Win32::Graphics::Gdi::{CreateDCW, DeleteDC, HDC};
    use windows_sys::Win32::UI::ColorSystem::{GetDeviceGammaRamp, SetDeviceGammaRamp};

    /// A device context for one monitor, closed when it goes.
    struct Screen(HDC);

    impl Screen {
        fn open(device: &str) -> Result<Self, String> {
            let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
            let (driver, device) = (wide("DISPLAY"), wide(device));
            // SAFETY: both texts end with a zero and live during the call.
            let dc = unsafe {
                CreateDCW(
                    driver.as_ptr(),
                    device.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                )
            };
            if dc.is_null() {
                return Err("Windows couldn't open this monitor".to_owned());
            }
            Ok(Self(dc))
        }
    }

    impl Drop for Screen {
        fn drop(&mut self) {
            // SAFETY: opened by `open`.
            unsafe { DeleteDC(self.0) };
        }
    }

    /// Which library has the settings of the card that drives the monitor.
    enum Maker {
        Nvidia,
        Amd,
    }

    fn maker(display: &Display) -> Result<Maker, String> {
        let name = display.adapter.to_ascii_lowercase();
        if name.contains("nvidia") {
            Ok(Maker::Nvidia)
        } else if name.contains("amd") || name.contains("radeon") || name.contains("ati ") {
            Ok(Maker::Amd)
        } else if name.contains("intel") {
            Err("Intel graphics don't let apps change these.".to_owned())
        } else {
            Err("Only NVIDIA and AMD graphics cards offer these.".to_owned())
        }
    }

    impl Hardware for System {
        fn displays(&mut self) -> Vec<Display> {
            core_system::displays::list()
        }

        fn read_ramp(&mut self, device: &str) -> Result<Ramp, String> {
            let screen = Screen::open(device)?;
            let mut ramp: Ramp = [[0; 256]; 3];
            // SAFETY: the buffer is the three times 256 words Windows fills.
            if unsafe { GetDeviceGammaRamp(screen.0, ramp.as_mut_ptr().cast()) } == 0 {
                return Err("Windows couldn't read the colours of this monitor".to_owned());
            }
            Ok(ramp)
        }

        fn write_ramp(&mut self, device: &str, ramp: &Ramp) -> Result<(), String> {
            let screen = Screen::open(device)?;
            // SAFETY: the buffer is the three times 256 words Windows reads.
            if unsafe { SetDeviceGammaRamp(screen.0, ramp.as_ptr().cast()) } == 0 {
                return Err(
                    "Windows refused these colours. Try milder settings; remote sessions and some drivers allow none."
                        .to_owned(),
                );
            }
            Ok(())
        }

        fn read_driver(&mut self, display: &Display) -> Result<Driver, String> {
            match maker(display)? {
                Maker::Nvidia => nvidia::read(&display.device),
                Maker::Amd => amd::read(&display.device),
            }
        }

        fn write_vibrance(&mut self, display: &Display, value: i32) -> Result<(), String> {
            match maker(display)? {
                Maker::Nvidia => nvidia::set_vibrance(&display.device, value),
                Maker::Amd => amd::set_saturation(&display.device, value),
            }
        }

        fn write_hue(&mut self, display: &Display, value: i32) -> Result<(), String> {
            match maker(display)? {
                Maker::Nvidia => nvidia::set_hue(&display.device, value),
                Maker::Amd => amd::set_hue(&display.device, value),
            }
        }
    }
}

#[cfg(not(windows))]
impl Hardware for System {
    fn displays(&mut self) -> Vec<Display> {
        Vec::new()
    }
    fn read_ramp(&mut self, _: &str) -> Result<Ramp, String> {
        Err("only on Windows".to_owned())
    }
    fn write_ramp(&mut self, _: &str, _: &Ramp) -> Result<(), String> {
        Err("only on Windows".to_owned())
    }
    fn read_driver(&mut self, _: &Display) -> Result<Driver, String> {
        Err("only on Windows".to_owned())
    }
    fn write_vibrance(&mut self, _: &Display, _: i32) -> Result<(), String> {
        Err("only on Windows".to_owned())
    }
    fn write_hue(&mut self, _: &Display, _: i32) -> Result<(), String> {
        Err("only on Windows".to_owned())
    }
}
