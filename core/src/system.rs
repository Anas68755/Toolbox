//! Live system numbers for the Dashboard.

use std::path::{Path, PathBuf};

use serde::Serialize;
use sysinfo::{Disks, System};

#[derive(Debug, Clone, Serialize)]
pub struct SystemSnapshot {
    /// Average load over all cores, in percent.
    pub cpu_usage: f32,
    pub cores: usize,
    pub cpu_name: String,
    pub mem_used: u64,
    pub mem_total: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    pub uptime_secs: u64,
    pub os_name: String,
    pub os_version: String,
    pub kernel: String,
    pub arch: String,
    /// Capacity and free space of the disk that holds the data folder, in bytes.
    pub data_total: u64,
    pub data_free: u64,
}

/// Keeps the sampler between calls: CPU usage is only meaningful relative to
/// the previous sample, so the monitor takes a first sample when it is created.
pub struct Monitor {
    sys: System,
    /// `None` only if the disk list could not be read at all.
    disks: Option<Disks>,
    data_dir: PathBuf,
    cpu_name: String,
}

impl Monitor {
    pub fn new(data_dir: impl Into<PathBuf>) -> Result<Self, sysinfo::Error> {
        let mut sys = System::new()?;
        sys.refresh_cpu_usage();
        let cpu_name = sys.cpus().first().map(|cpu| cpu.name()).unwrap_or_default().to_string();
        Ok(Self {
            sys,
            disks: Disks::new_with_refreshed_list().ok(),
            data_dir: data_dir.into(),
            cpu_name,
        })
    }
    pub fn snapshot(&mut self) -> SystemSnapshot {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        if let Some(disks) = self.disks.as_mut() {
            disks.refresh(true);
        }
        let (data_total, data_free) = self.disks.as_ref().map_or((0, 0), |d| disk_for(d, &self.data_dir));
        SystemSnapshot {
            cpu_usage: self.sys.global_cpu_usage(),
            cores: self.sys.cpus().len(),
            cpu_name: self.cpu_name.clone(),
            mem_used: self.sys.used_memory(),
            mem_total: self.sys.total_memory(),
            swap_used: self.sys.used_swap(),
            swap_total: self.sys.total_swap(),
            uptime_secs: System::uptime().unwrap_or(0),
            os_name: System::name().unwrap_or_default(),
            os_version: System::long_os_version().unwrap_or_default(),
            kernel: System::kernel_version().unwrap_or_default(),
            arch: System::cpu_arch(),
            data_total,
            data_free,
        }
    }
}

/// Capacity and free space of the mounted disk that contains `path`
/// (the longest mount point that is a prefix of the path).
fn disk_for(disks: &Disks, path: &Path) -> (u64, u64) {
    disks.iter()
        .filter(|disk| path.starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().as_os_str().len())
        .map(|disk| (disk.total_space(), disk.available_space()))
        .unwrap_or((0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_reports_plausible_numbers() {
        let mut monitor = Monitor::new(std::env::temp_dir()).unwrap();
        monitor.snapshot(); // second sample makes the CPU usage meaningful
        let s = monitor.snapshot();
        assert!(s.cores >= 1);
        assert!(s.mem_total > 0 && s.mem_used <= s.mem_total);
        assert!((0.0..=100.0).contains(&s.cpu_usage));
        assert!(s.uptime_secs > 0);
        assert!(s.data_total > 0 && s.data_free <= s.data_total);
        assert!(s.arch.len() > 0);
    }

    #[test]
    fn disk_for_prefers_the_longest_mount_point() {
        let disks = Disks::new_with_refreshed_list().unwrap();
        let root = Path::new("/");
        let (total, _) = disk_for(&disks, root);
        assert!(total > 0);
        let nested = root.join("some/folder");
        assert_eq!(disk_for(&disks, &nested).0, total);
    }
}
