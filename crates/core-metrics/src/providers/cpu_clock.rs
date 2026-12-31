// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Live CPU clock. sysinfo reports the base clock on Windows (it never
//! changes), so the current speed is the base clock times Windows'
//! "% Processor Performance" counter, the same source Task Manager uses.
//! Read through PDH in-process: no command or console is started.

#[cfg(windows)]
mod imp {
    use windows::Win32::System::Performance::{
        PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW,
        PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue, PdhOpenQueryW,
    };
    use windows::core::w;

    /// An open PDH query on `\Processor Information(_Total)\% Processor Performance`.
    pub struct CpuClock {
        query: PDH_HQUERY,
        counter: PDH_HCOUNTER,
    }

    // The handles are only used from the sampler's own thread.
    unsafe impl Send for CpuClock {}

    impl CpuClock {
        pub fn open() -> Option<Self> {
            let mut query = PDH_HQUERY::default();
            let mut counter = PDH_HCOUNTER::default();
            unsafe {
                if PdhOpenQueryW(None, 0, &mut query) != 0 {
                    return None;
                }
                let path = w!("\\Processor Information(_Total)\\% Processor Performance");
                if PdhAddEnglishCounterW(query, path, 0, &mut counter) != 0 {
                    PdhCloseQuery(query);
                    return None;
                }
                // Rate counters need two collections; this is the first.
                PdhCollectQueryData(query);
            }
            Some(Self { query, counter })
        }

        /// Current MHz from the base MHz, or `None` until a value is ready.
        pub fn current_mhz(&mut self, base_mhz: u64) -> Option<u32> {
            let mut value = PDH_FMT_COUNTERVALUE::default();
            unsafe {
                if PdhCollectQueryData(self.query) != 0 {
                    return None;
                }
                if PdhGetFormattedCounterValue(self.counter, PDH_FMT_DOUBLE, None, &mut value) != 0
                {
                    return None;
                }
                let percent = value.Anonymous.doubleValue;
                (percent > 0.0 && base_mhz > 0)
                    .then(|| (base_mhz as f64 * percent / 100.0).round() as u32)
            }
        }
    }

    impl Drop for CpuClock {
        fn drop(&mut self) {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    /// The files in which the kernel says how fast each processor runs.
    pub struct CpuClock(Vec<std::path::PathBuf>);
    impl CpuClock {
        pub fn open() -> Option<Self> {
            let files: Vec<_> = std::fs::read_dir("/sys/devices/system/cpu")
                .ok()?
                .flatten()
                .map(|entry| entry.path().join("cpufreq/scaling_cur_freq"))
                .filter(|file| file.is_file())
                .collect();
            (!files.is_empty()).then_some(Self(files))
        }
        /// The mean of all, as the Task Manager of Windows shows it.
        pub fn current_mhz(&mut self, _base_mhz: u64) -> Option<u32> {
            let all: Vec<u64> = self
                .0
                .iter()
                .filter_map(|file| std::fs::read_to_string(file).ok()?.trim().parse().ok())
                .collect();
            let count = u64::try_from(all.len()).ok().filter(|count| *count > 0)?;
            u32::try_from(all.iter().sum::<u64>() / count / 1000).ok()
        }
    }
}

pub use imp::CpuClock;
