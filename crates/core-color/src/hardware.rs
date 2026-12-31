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

/// Plasma gives every monitor a colour profile. A grade becomes one: its ramp
/// is the calibration in it, and vibrance and hue move its three colours.
#[cfg(not(windows))]
mod imp {
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use super::{Control, Display, Driver, Hardware, Ramp, System};
    use crate::profile;

    const VIBRANCE: Control = Control {
        current: 50,
        default: 50,
        min: 0,
        max: 100,
    };
    const HUE: Control = Control {
        current: 0,
        default: 0,
        min: 0,
        max: 359,
    };

    /// What one monitor shows.
    #[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Look {
        device: String,
        ramp: Vec<Vec<u16>>,
        vibrance: i32,
        hue: i32,
    }

    impl Look {
        fn plain(device: &str) -> Self {
            Self {
                device: device.to_owned(),
                ramp: straight().iter().map(|channel| channel.to_vec()).collect(),
                vibrance: VIBRANCE.default,
                hue: HUE.default,
            }
        }

        fn ramp(&self) -> Option<Ramp> {
            let mut ramp: Ramp = [[0; 256]; 3];
            for (to, from) in ramp.iter_mut().zip(&self.ramp) {
                to.copy_from_slice(from.get(..256)?);
            }
            (self.ramp.len() == 3).then_some(ramp)
        }
    }

    fn straight() -> Ramp {
        std::array::from_fn(|_| std::array::from_fn(|level| level as u16 * 257))
    }

    /// Asked for so often while a slider moves that it is kept for a moment.
    static LAST: Mutex<Vec<(Instant, Look)>> = Mutex::new(Vec::new());
    const FRESH: Duration = Duration::from_secs(2);

    fn folder() -> Option<PathBuf> {
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))?;
        Some(data.join("glassisle/colours"))
    }

    fn kscreen(arguments: &[String]) -> Result<Vec<u8>, String> {
        // Without a session it waits for one for ever.
        if std::env::var_os("WAYLAND_DISPLAY").is_none() {
            return Err("Colours of monitors need Plasma on Wayland".to_owned());
        }
        let output = core_system::os::hidden_command("timeout")
            .args(["5", "kscreen-doctor"])
            .args(arguments)
            .output()
            .map_err(|error| format!("kscreen-doctor did not start: {error}"))?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err("Plasma refused these colours".to_owned())
        }
    }

    /// `sRGB`, `EDID` or `ICC`. Only the file of KWin tells it.
    fn source_of(device: &str) -> Option<String> {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
        let text = std::fs::read(config.join("kwinoutputconfig.json")).ok()?;
        source_in(&serde_json::from_slice(&text).ok()?, device)
    }
    pub(super) fn source_in(all: &serde_json::Value, device: &str) -> Option<String> {
        all.as_array()?
            .iter()
            .filter(|part| part["name"] == "outputs")
            .filter_map(|part| part["data"].as_array())
            .flatten()
            .find(|output| output["connectorName"] == device)?["colorProfileSource"]
            .as_str()
            .map(str::to_owned)
    }

    /// The profile of that monitor now; empty without one.
    fn profile_of(device: &str) -> Result<String, String> {
        let said = kscreen(&["-j".to_owned()])?;
        let value: serde_json::Value =
            serde_json::from_slice(&said).map_err(|error| error.to_string())?;
        value["outputs"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|output| output["name"] == device)
            .map(|output| {
                output["iccProfilePath"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            })
            .ok_or_else(|| "This monitor is not there any more".to_owned())
    }

    fn look(device: &str) -> Result<Look, String> {
        let kept = LAST.lock().unwrap().iter().find_map(|(at, look)| {
            (look.device == device && at.elapsed() < FRESH).then(|| look.clone())
        });
        if let Some(look) = kept {
            return Ok(look);
        }
        let path = profile_of(device)?;
        let look = if path.is_empty() {
            Look::plain(device)
        } else if folder().is_some_and(|folder| Path::new(&path).starts_with(folder)) {
            std::fs::read(Path::new(&path).with_extension("json"))
                .ok()
                .and_then(|text| serde_json::from_slice(&text).ok())
                .filter(|look: &Look| look.ramp().is_some())
                .unwrap_or_else(|| Look::plain(device))
        } else {
            return Err(
                "This monitor has a colour profile already. Take it away in the display settings of Plasma first."
                    .to_owned(),
            );
        };
        keep(&look);
        Ok(look)
    }

    fn keep(look: &Look) {
        let mut last = LAST.lock().unwrap();
        last.retain(|(_, old)| old.device != look.device);
        last.push((Instant::now(), look.clone()));
    }

    fn show(look: &Look) -> Result<(), String> {
        let folder = folder().ok_or("There is no folder for the colours")?;
        let ramp = look.ramp().ok_or("These colours are damaged")?;
        // The name of the screen is part of a file name and of a command.
        if !look
            .device
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Err("The name of this monitor is not one Plasma uses".to_owned());
        }
        let set = |what: &str, value: &str| format!("output.{}.{what}.{value}", look.device);
        if *look == Look::plain(&look.device) {
            let before = std::fs::read_to_string(folder.join(format!("{}.before", look.device)));
            let source = match before.as_deref() {
                Ok("EDID") => "EDID",
                _ => "sRGB",
            };
            kscreen(&[set("iccprofile", ""), set("colorProfileSource", source)])?;
            forget(&folder, &look.device, None);
        } else {
            std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
            // Where its colours came from before the first change of ours.
            if let Some(source) = source_of(&look.device).filter(|source| source != "ICC") {
                let _ = std::fs::write(folder.join(format!("{}.before", look.device)), source);
            }
            // Another name each time: Plasma reads a profile it has only once.
            let moment = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_millis());
            let file = folder.join(format!("{}_{moment}.icc", look.device));
            let saturation = 2f64.powf(f64::from(look.vibrance - 50) / 50.0);
            let bytes = profile::write(&ramp, saturation, f64::from(look.hue));
            std::fs::write(&file, bytes).map_err(|error| error.to_string())?;
            let text = serde_json::to_vec(look).map_err(|error| error.to_string())?;
            std::fs::write(file.with_extension("json"), text).map_err(|error| error.to_string())?;
            kscreen(&[
                set("iccprofile", &file.display().to_string()),
                set("colorProfileSource", "ICC"),
            ])?;
            forget(&folder, &look.device, file.file_stem());
        }
        keep(look);
        Ok(())
    }

    /// Takes away the older profiles of that monitor, which this app made.
    fn forget(folder: &Path, device: &str, but: Option<&std::ffi::OsStr>) {
        let start = format!("{device}_");
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let ours = entry.file_name().to_string_lossy().starts_with(&start);
            if ours && path.file_stem() != but {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    impl Hardware for System {
        fn displays(&mut self) -> Vec<Display> {
            core_system::displays::list()
        }

        fn read_ramp(&mut self, device: &str) -> Result<Ramp, String> {
            look(device)?
                .ramp()
                .ok_or_else(|| "These colours are damaged".to_owned())
        }

        fn write_ramp(&mut self, device: &str, ramp: &Ramp) -> Result<(), String> {
            let mut look = look(device)?;
            look.ramp = ramp.iter().map(|channel| channel.to_vec()).collect();
            show(&look)
        }

        fn read_driver(&mut self, display: &Display) -> Result<Driver, String> {
            let look = look(&display.device)?;
            let now = |control: Control, current| Some(Control { current, ..control });
            Ok(Driver {
                vibrance: now(VIBRANCE, look.vibrance),
                hue: now(HUE, look.hue),
            })
        }

        fn write_vibrance(&mut self, display: &Display, value: i32) -> Result<(), String> {
            let mut look = look(&display.device)?;
            look.vibrance = value.clamp(VIBRANCE.min, VIBRANCE.max);
            show(&look)
        }

        fn write_hue(&mut self, display: &Display, value: i32) -> Result<(), String> {
            let mut look = look(&display.device)?;
            look.hue = value.rem_euclid(360);
            show(&look)
        }
    }
}

#[cfg(all(test, not(windows)))]
#[test]
fn reads_where_the_colours_come_from() {
    let all = serde_json::json!([{ "name": "setups" }, { "name": "outputs", "data": [
        { "connectorName": "eDP-1", "colorProfileSource": "EDID" }, { "connectorName": "DP-1" }
    ]}]);
    let of = |device| imp::source_in(&all, device);
    assert_eq!(
        (of("eDP-1").as_deref(), of("DP-1"), of("x")),
        (Some("EDID"), None, None)
    );
}
