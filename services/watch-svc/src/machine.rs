//! Компьютер, на котором работает сервер: процессор, память и диск.

use crate::services::Judge;
use serde::Serialize;
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
};
use sysinfo::{Disks, System};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Load {
    pub cpu_percent: f64,
    pub memory_percent: f64,
    pub disk_percent: f64,
    pub disk_free_bytes: u64,
    /// Ниже этого нагрузка не опускалась пять минут. Короткий всплеск никому не мешает.
    #[serde(skip)]
    pub steady: Steady,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steady {
    pub cpu_percent: f64,
    pub memory_percent: f64,
}

/// Последние замеры процессора и памяти.
#[derive(Default)]
struct Recent(VecDeque<(f64, f64)>);

impl Recent {
    fn add(&mut self, cpu: f64, memory: f64) -> Steady {
        self.0.push_back((cpu, memory));
        if self.0.len() < Judge::WINDOW {
            return Steady::default();
        }
        while self.0.len() > Judge::WINDOW {
            self.0.pop_front();
        }
        let lowest = |pick: fn(&(f64, f64)) -> f64| self.0.iter().map(pick).fold(100.0, f64::min);
        Steady {
            cpu_percent: lowest(|(cpu, _)| *cpu),
            memory_percent: lowest(|(_, memory)| *memory),
        }
    }
}

pub struct Machine {
    /// `None`, если система не дает себя измерять. Наблюдение от этого не останавливается.
    system: Option<System>,
    recent: Recent,
    /// Диск, за которым следим: на нем лежит история наблюдений и обычно база.
    path: PathBuf,
}

#[allow(clippy::cast_precision_loss)]
fn percent(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        100.0 * part as f64 / whole as f64
    }
}

impl Machine {
    #[must_use]
    pub fn new(path: &Path) -> Self {
        let mut system = System::new().ok();
        // Загрузка считается между двумя замерами, первый без этого показал бы 100%
        if let Some(system) = &mut system {
            system.refresh_cpu_usage();
        }
        Self {
            system,
            recent: Recent::default(),
            path: std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()),
        }
    }

    pub fn measure(&mut self) -> Load {
        let (mut cpu_percent, mut memory_percent) = (0.0, 0.0);
        if let Some(system) = &mut self.system {
            system.refresh_cpu_usage();
            system.refresh_memory();
            cpu_percent = f64::from(system.global_cpu_usage());
            memory_percent = percent(system.used_memory(), system.total_memory());
        }
        let disks = Disks::new_with_refreshed_list().ok();
        // Папка может лежать на диске, подключенном внутрь другого: нужен самый близкий
        let disk = disks
            .iter()
            .flatten()
            .filter(|disk| self.path.starts_with(disk.mount_point()))
            .max_by_key(|disk| disk.mount_point().as_os_str().len());
        let (free, total) = disk.map_or((0, 0), |d| (d.available_space(), d.total_space()));
        Load {
            cpu_percent,
            memory_percent,
            disk_percent: percent(total.saturating_sub(free), total),
            disk_free_bytes: free,
            steady: self.recent.add(cpu_percent, memory_percent),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_burst_is_not_a_steady_load() {
        let mut recent = Recent::default();
        for _ in 1..Judge::WINDOW {
            assert_eq!(recent.add(99.0, 50.0), Steady::default(), "рано судить");
        }
        assert!(recent.add(99.0, 50.0).cpu_percent > 98.0);
        assert!(recent.add(10.0, 50.0).cpu_percent < 11.0);
        for _ in 1..Judge::WINDOW {
            assert!(recent.add(99.0, 50.0).cpu_percent < 11.0);
        }
        assert!(recent.add(99.0, 50.0).cpu_percent > 98.0, "спад забыт");
    }

    #[test]
    fn a_real_machine_has_memory_and_a_disk() {
        let load = Machine::new(Path::new(".")).measure();
        assert!((0.0..=100.0).contains(&load.cpu_percent), "{load:?}");
        assert!(load.memory_percent > 0.0 && load.memory_percent <= 100.0);
        assert!(load.disk_percent > 0.0 && load.disk_free_bytes > 0);
        assert!(percent(1, 0).abs() < f64::EPSILON);
    }
}
