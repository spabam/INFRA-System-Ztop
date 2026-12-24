// Copyrights to Andrea Bodei 2026-2036 www.andreabodei.com
// SPDX-License-Identifier: MIT OR Apache-2.0

//! AMD Radeon backend. Everything comes from the kernel: the device's sysfs
//! files, its hwmon sensors and the DRM `fdinfo` of each client process. No
//! userspace library or helper program is loaded or run.

use anyhow::{anyhow, Result};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use super::gpu::{GpuBackend, GpuSampleStatus, GpuSnapshot, GpuVendor, PerPidGpu};

const AMD_PCI_VENDOR: u16 = 0x1002;
/// Per-process figures are refreshed once a second: they need one `readlink`
/// per open file of every GPU client, which the 250 ms device cadence would
/// repeat four times for a column that is read at the refresh interval.
const PROC_SCAN_INTERVAL: Duration = Duration::from_secs(1);
/// The second scan is allowed early, so that a one-shot `--json` run, which
/// polls twice 250 ms apart, already has engine-time deltas for GPU%.
const PROC_FIRST_DELTA_INTERVAL: Duration = Duration::from_millis(200);
/// How often every process is searched for DRM files. Between searches only
/// the processes already known to hold one are read.
const PROC_DISCOVERY_INTERVAL: Duration = Duration::from_secs(5);
/// Longest device name kept; names come from files on the host.
const NAME_MAX_CHARS: usize = 96;

/// Where the backend reads from. Tests point these at fixture trees.
pub struct Roots {
    /// `/sys/class/drm`
    pub drm: PathBuf,
    /// `/proc`
    pub proc: PathBuf,
    /// libdrm's `amdgpu.ids` candidates, then `pci.ids` candidates.
    pub amdgpu_ids: Vec<PathBuf>,
    pub pci_ids: Vec<PathBuf>,
}

impl Roots {
    fn system() -> Self {
        Self {
            drm: "/sys/class/drm".into(),
            proc: "/proc".into(),
            amdgpu_ids: vec!["/usr/share/libdrm/amdgpu.ids".into()],
            pci_ids: vec![
                "/usr/share/hwdata/pci.ids".into(),
                "/usr/share/misc/pci.ids".into(),
                "/usr/share/pci.ids".into(),
            ],
        }
    }
}

struct Device {
    index: u32,
    /// `pci-<slot>`: the same card keeps it across reboots.
    id: String,
    name: String,
    /// `/sys/class/drm/cardN/device`
    dir: PathBuf,
    hwmon: Option<PathBuf>,
    /// `amdgpu` driver. The legacy `radeon` driver exports a temperature only.
    full: bool,
    /// Integrated GPU: its video memory is the part of the RAM the firmware
    /// reserves for it (the carve-out). The system RAM it may borrow on top
    /// (GTT) is already counted as RAM and is reported apart, never added.
    unified: bool,
}

pub struct AmdProbe {
    devices: Vec<Device>,
    /// PCI slots in `devices` order, as `drm-pdev` names them.
    slots: Vec<String>,
    procs: Option<ProcScanner>,
}

impl AmdProbe {
    pub fn init(first_index: u32, pid_gpu_enabled: bool, verbose: bool) -> Result<Self> {
        Self::init_at(&Roots::system(), first_index, pid_gpu_enabled, verbose)
    }

    pub fn init_at(
        roots: &Roots,
        first_index: u32,
        pid_gpu_enabled: bool,
        verbose: bool,
    ) -> Result<Self> {
        let mut devices = Vec::new();
        let mut slots = Vec::new();
        for (card, dir) in discover(&roots.drm) {
            let uevent = fs::read_to_string(dir.join("uevent")).unwrap_or_default();
            let driver = uevent_value(&uevent, "DRIVER").unwrap_or_default();
            let full = match driver {
                "amdgpu" => true,
                "radeon" => false,
                _ => continue,
            };
            let hwmon = find_hwmon(&dir);
            if !full && hwmon_temp_c(hwmon.as_deref()).is_none() {
                // A legacy card without a readable sensor has nothing to show.
                continue;
            }
            let slot = uevent_value(&uevent, "PCI_SLOT_NAME")
                .filter(|slot| valid_slot(slot))
                .map(str::to_owned)
                .unwrap_or_else(|| format!("card{card}"));
            let unified = full && is_unified(&dir, hwmon.as_deref());
            let device_id = read_hex(&dir.join("device")).unwrap_or(0) as u16;
            let revision = read_hex(&dir.join("revision")).map(|rev| rev as u8);
            let name = device_name(roots, device_id, revision, unified);
            let index = first_index + devices.len() as u32;
            if verbose {
                eprintln!(
                    "ztop: AMD init OK; device {index} = \"{name}\" ({slot}, driver {driver}, {})",
                    if unified {
                        "unified memory"
                    } else {
                        "dedicated memory"
                    }
                );
            }
            devices.push(Device {
                index,
                id: format!("pci-{slot}"),
                name,
                dir,
                hwmon,
                full,
                unified,
            });
            slots.push(slot);
        }
        if devices.is_empty() {
            return Err(anyhow!("no AMD Radeon device with the amdgpu driver"));
        }
        if verbose && !pid_gpu_enabled {
            eprintln!("ztop:   per-process GPU accounting disabled via --no-pid-gpu");
        }
        Ok(Self {
            devices,
            slots,
            procs: pid_gpu_enabled.then(|| ProcScanner::new(roots.proc.clone())),
        })
    }

    pub fn poll_at(&mut self, now: Instant) -> Result<Vec<GpuSnapshot>> {
        if let Some(procs) = self.procs.as_mut() {
            procs.refresh(now, &self.slots);
        }
        let mut snaps = Vec::with_capacity(self.devices.len());
        for (position, device) in self.devices.iter_mut().enumerate() {
            let Some(mut snap) = device.sample() else {
                continue;
            };
            if let Some(procs) = self.procs.as_ref() {
                snap.per_pid = procs.per_pid(position);
            }
            snaps.push(snap);
        }
        if snaps.is_empty() {
            return Err(anyhow!("no AMD device produced a sample"));
        }
        Ok(snaps)
    }
}

impl GpuBackend for AmdProbe {
    fn poll(&mut self) -> Result<Vec<GpuSnapshot>> {
        self.poll_at(Instant::now())
    }
}

impl Device {
    fn sample(&mut self) -> Option<GpuSnapshot> {
        // A discrete card of a hybrid laptop sleeps while unused. Its sensor
        // and load files would wake it, so only the memory counters, which
        // the driver keeps in RAM, are read while it is suspended.
        let asleep =
            read_trimmed(&self.dir.join("power/runtime_status")).as_deref() == Some("suspended");
        if self.hwmon.is_none() {
            self.hwmon = find_hwmon(&self.dir);
        }
        let (temp_c, power_w) = if asleep {
            (None, None)
        } else {
            (
                hwmon_temp_c(self.hwmon.as_deref()),
                hwmon_power_w(self.hwmon.as_deref()),
            )
        };

        let mut snap = GpuSnapshot {
            index: self.index,
            id: self.id.clone(),
            name: self.name.clone(),
            vendor: GpuVendor::Amd,
            sampled_at_unix_ms: super::sampled_at_unix_ms(),
            status: GpuSampleStatus::Fresh,
            util_pct: None,
            util_peak_pct: None,
            temp_c,
            power_w,
            vram_used_bytes: 0,
            vram_peak_used_bytes: None,
            vram_total_bytes: 0,
            unified_memory: self.unified,
            shared_used_bytes: None,
            shared_total_bytes: None,
            per_pid: HashMap::new(),
        };
        if !self.full {
            // Legacy driver: the temperature is the whole sample.
            return temp_c.map(|_| snap);
        }

        let vram_used = read_u64(&self.dir.join("mem_info_vram_used"))?;
        let vram_total = read_u64(&self.dir.join("mem_info_vram_total"))?;
        let shared_used = read_u64(&self.dir.join("mem_info_gtt_used"));
        let shared_total = read_u64(&self.dir.join("mem_info_gtt_total"));
        snap.shared_used_bytes = shared_used;
        snap.shared_total_bytes = shared_total;
        // VRAM is the dedicated pool on every card. The shared pool is system
        // RAM: adding it would count that memory in both the RAM and the VRAM
        // rows, and RAM plus VRAM would exceed what the machine has.
        snap.vram_used_bytes = vram_used;
        snap.vram_total_bytes = vram_total;
        snap.util_pct = if asleep {
            Some(0)
        } else {
            read_u64(&self.dir.join("gpu_busy_percent")).map(|pct| pct.min(100) as u32)
        };
        Some(snap)
    }
}

/// `(card number, device folder)` of every DRM card whose PCI vendor is AMD,
/// in card order. Connector entries (`card0-DP-1`) are not cards.
fn discover(drm: &Path) -> Vec<(u32, PathBuf)> {
    let mut cards: Vec<(u32, PathBuf)> = fs::read_dir(drm)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let number = name.to_str()?.strip_prefix("card")?.parse::<u32>().ok()?;
            let dir = entry.path().join("device");
            (read_hex(&dir.join("vendor")) == Some(u64::from(AMD_PCI_VENDOR)))
                .then_some((number, dir))
        })
        .collect();
    cards.sort_by_key(|(number, _)| *number);
    cards
}

fn uevent_value<'a>(uevent: &'a str, key: &str) -> Option<&'a str> {
    uevent
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .map(str::trim)
}

/// A PCI address such as `0000:95:00.0`.
fn valid_slot(slot: &str) -> bool {
    (1..=16).contains(&slot.len())
        && slot
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b':' || byte == b'.')
}

fn find_hwmon(dir: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir.join("hwmon"))
        .ok()?
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("hwmon"))
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found.into_iter().next()
}

/// The driver creates the `uma` folder (carve-out control) and the `vddnb`
/// voltage rail only for integrated GPUs.
fn is_unified(dir: &Path, hwmon: Option<&Path>) -> bool {
    dir.join("uma").is_dir()
        || hwmon
            .and_then(|hwmon| read_trimmed(&hwmon.join("in1_label")))
            .is_some_and(|label| label == "vddnb")
}

fn hwmon_temp_c(hwmon: Option<&Path>) -> Option<u32> {
    let millidegrees = read_trimmed(&hwmon?.join("temp1_input"))?
        .parse::<i64>()
        .ok()?;
    u32::try_from((millidegrees + 500).div_euclid(1000)).ok()
}

/// Watts to one decimal, from the averaged reading where the card has one.
fn hwmon_power_w(hwmon: Option<&Path>) -> Option<f32> {
    let hwmon = hwmon?;
    let microwatts = read_u64(&hwmon.join("power1_average"))
        .or_else(|| read_u64(&hwmon.join("power1_input")))?;
    Some((microwatts as f64 / 100_000.0).round() as f32 / 10.0)
}

fn read_trimmed(path: &Path) -> Option<String> {
    Some(fs::read_to_string(path).ok()?.trim().to_owned())
}

fn read_u64(path: &Path) -> Option<u64> {
    read_trimmed(path)?.parse().ok()
}

fn read_hex(path: &Path) -> Option<u64> {
    let text = read_trimmed(path)?;
    u64::from_str_radix(text.trim_start_matches("0x"), 16).ok()
}

/// The marketing name: libdrm's table (exact device and revision), then, for
/// an integrated GPU, the name the processor carries (`... w/ Radeon 890M`),
/// then the PCI database, then the bare PCI identifier.
fn device_name(roots: &Roots, device: u16, revision: Option<u8>, unified: bool) -> String {
    let name = revision
        .and_then(|revision| {
            roots
                .amdgpu_ids
                .iter()
                .filter_map(|path| fs::read_to_string(path).ok())
                .find_map(|table| amdgpu_ids_name(&table, device, revision))
        })
        .or_else(|| {
            unified
                .then(|| fs::read_to_string(roots.proc.join("cpuinfo")).ok())
                .flatten()
                .and_then(|cpuinfo| cpu_graphics_name(&cpuinfo))
        })
        .or_else(|| {
            roots
                .pci_ids
                .iter()
                .filter_map(|path| fs::read_to_string(path).ok())
                .find_map(|table| pci_ids_name(&table, device))
                .map(|name| format!("AMD {name}"))
        })
        .unwrap_or_else(|| format!("AMD Radeon [{AMD_PCI_VENDOR:04x}:{device:04x}]"));
    sanitize_name(&name)
}

/// `1586,\tC1,\tAMD Radeon 8060S Graphics`
fn amdgpu_ids_name(table: &str, device: u16, revision: u8) -> Option<String> {
    table.lines().find_map(|line| {
        let mut fields = line.splitn(3, ',').map(str::trim);
        let id = u16::from_str_radix(fields.next()?, 16).ok()?;
        let rev = u8::from_str_radix(fields.next()?, 16).ok()?;
        let name = fields.next()?;
        (id == device && rev == revision && !name.is_empty()).then(|| name.to_owned())
    })
}

/// `model name : AMD Ryzen AI 9 HX 370 w/ Radeon 890M` -> `AMD Radeon 890M`
fn cpu_graphics_name(cpuinfo: &str) -> Option<String> {
    let model = cpuinfo
        .lines()
        .find_map(|line| line.strip_prefix("model name")?.split_once(':'))?
        .1;
    let graphics = model.split_once(" w/ ")?.1.trim();
    graphics
        .starts_with("Radeon")
        .then(|| format!("AMD {graphics}"))
}

/// The device line (one leading tab) inside the AMD vendor block.
fn pci_ids_name(table: &str, device: u16) -> Option<String> {
    let vendor = format!("{AMD_PCI_VENDOR:04x}");
    let wanted = format!("{device:04x}");
    table
        .lines()
        .skip_while(|line| !line.starts_with(&vendor))
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with(['\t', '#']))
        .find_map(|line| {
            let entry = line.strip_prefix('\t')?;
            let (id, name) = entry.split_once("  ")?;
            (!entry.starts_with('\t') && id == wanted).then(|| name.trim().to_owned())
        })
}

/// Names come from host files and end on a terminal: drop control characters
/// and bound the length.
fn sanitize_name(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(NAME_MAX_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// What one DRM client (an open file of the card) of a process reports.
#[derive(Debug, Default, PartialEq)]
struct ClientInfo {
    slot: Option<String>,
    client_id: Option<u64>,
    vram_bytes: u64,
    shared_bytes: u64,
    /// `(engine, busy nanoseconds since the client opened the card)`
    engines: Vec<(String, u64)>,
}

/// Parse the DRM part of `/proc/<pid>/fdinfo/<fd>`; `None` for other files.
fn parse_fdinfo(text: &str) -> Option<ClientInfo> {
    let mut info = ClientInfo::default();
    let mut is_drm = false;
    // amdgpu's own `drm-memory-*` keys, then the generic resident and total
    // ones that newer kernels print for every driver.
    let mut vram: [Option<u64>; 3] = [None; 3];
    let mut shared: [Option<u64>; 3] = [None; 3];
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "drm-driver" => is_drm = true,
            "drm-pdev" => info.slot = Some(value.to_owned()),
            "drm-client-id" => info.client_id = value.parse().ok(),
            "drm-memory-vram" => vram[0] = parse_size(value),
            "drm-resident-vram" => vram[1] = parse_size(value),
            "drm-total-vram" => vram[2] = parse_size(value),
            "drm-memory-gtt" => shared[0] = parse_size(value),
            "drm-resident-gtt" => shared[1] = parse_size(value),
            "drm-total-gtt" => shared[2] = parse_size(value),
            _ => {
                if let Some(engine) = key.strip_prefix("drm-engine-") {
                    // `drm-engine-capacity-<name>` is a count, not a time.
                    if let Some(ns) = value.strip_suffix("ns") {
                        if let Ok(ns) = ns.trim().parse() {
                            info.engines.push((engine.to_owned(), ns));
                        }
                    }
                }
            }
        }
    }
    info.vram_bytes = vram.into_iter().flatten().next().unwrap_or(0);
    info.shared_bytes = shared.into_iter().flatten().next().unwrap_or(0);
    is_drm.then_some(info)
}

/// `271124 KiB`, `12 MiB` or a bare byte count.
fn parse_size(value: &str) -> Option<u64> {
    let mut parts = value.split_whitespace();
    let number: u64 = parts.next()?.parse().ok()?;
    let unit: u64 = match parts.next() {
        None => 1,
        Some("KiB") => 1 << 10,
        Some("MiB") => 1 << 20,
        Some("GiB") => 1 << 30,
        Some(_) => return None,
    };
    Some(number.saturating_mul(unit))
}

#[derive(Default, Clone, Copy)]
struct ProcUsage {
    vram_bytes: u64,
    shared_bytes: u64,
    util_pct: Option<u32>,
}

/// Busy time of one engine of one client: `(pid, device, client, engine)`.
type EngineKey = (u32, usize, u64, String);

struct ProcScanner {
    proc_root: PathBuf,
    /// Processes that held a DRM file at the last search of all processes.
    candidates: Vec<u32>,
    last_discovery: Option<Instant>,
    last_scan: Option<Instant>,
    /// True once a scan had an earlier one to take engine-time deltas from.
    primed: bool,
    engine_ns: HashMap<EngineKey, u64>,
    /// `(device position, pid)` -> usage at the last scan.
    usage: HashMap<(usize, u32), ProcUsage>,
}

impl ProcScanner {
    fn new(proc_root: PathBuf) -> Self {
        Self {
            proc_root,
            candidates: Vec::new(),
            last_discovery: None,
            last_scan: None,
            primed: false,
            engine_ns: HashMap::new(),
            usage: HashMap::new(),
        }
    }

    /// Dedicated memory and GPU% per process. Memory a process holds in the
    /// shared pool is system RAM and stays out of its VRAM figure.
    fn per_pid(&self, device: usize) -> HashMap<u32, PerPidGpu> {
        self.usage
            .iter()
            .filter(|((position, _), _)| *position == device)
            .map(|((_, pid), usage)| {
                (
                    *pid,
                    PerPidGpu {
                        util_pct: usage.util_pct,
                        vram_bytes: usage.vram_bytes,
                    },
                )
            })
            .collect()
    }

    fn refresh(&mut self, now: Instant, slots: &[String]) {
        let elapsed = self.last_scan.map(|last| now.duration_since(last));
        let interval = if self.primed {
            PROC_SCAN_INTERVAL
        } else {
            PROC_FIRST_DELTA_INTERVAL
        };
        if elapsed.is_some_and(|elapsed| elapsed < interval) {
            return;
        }
        let discover = self
            .last_discovery
            .is_none_or(|last| now.duration_since(last) >= PROC_DISCOVERY_INTERVAL);
        let pids = if discover {
            self.last_discovery = Some(now);
            all_pids(&self.proc_root)
        } else {
            std::mem::take(&mut self.candidates)
        };

        let mut candidates = Vec::new();
        let mut engine_ns: HashMap<EngineKey, u64> = HashMap::new();
        let mut usage: HashMap<(usize, u32), ProcUsage> = HashMap::new();
        // Engine time since the last scan, per `(device, pid, engine group)`.
        let mut busy_ns: HashMap<(usize, u32, String), u64> = HashMap::new();
        for pid in pids {
            let Some(clients) = scan_pid(&self.proc_root, pid, slots) else {
                continue;
            };
            candidates.push(pid);
            for (device, client_id, info) in clients {
                let entry = usage.entry((device, pid)).or_default();
                entry.vram_bytes = entry.vram_bytes.saturating_add(info.vram_bytes);
                entry.shared_bytes = entry.shared_bytes.saturating_add(info.shared_bytes);
                for (engine, ns) in info.engines {
                    let key = (pid, device, client_id, engine);
                    if let Some(previous) = self.engine_ns.get(&key) {
                        // Rendering and compute run on the same hardware
                        // queue; the video engines are separate blocks.
                        let group = match key.3.as_str() {
                            "gfx" | "compute" => "render".to_owned(),
                            other => other.to_owned(),
                        };
                        let delta = busy_ns.entry((device, pid, group)).or_default();
                        *delta = delta.saturating_add(ns.saturating_sub(*previous));
                    }
                    engine_ns.insert(key, ns);
                }
            }
        }
        if let Some(elapsed) = elapsed.filter(|elapsed| !elapsed.is_zero()) {
            let elapsed_ns = elapsed.as_nanos() as f64;
            for ((device, pid, _), ns) in busy_ns {
                let pct = ((ns as f64 / elapsed_ns) * 100.0).round().min(100.0) as u32;
                if let Some(entry) = usage.get_mut(&(device, pid)) {
                    entry.util_pct = Some(entry.util_pct.map_or(pct, |seen| seen.max(pct)));
                }
            }
        }
        self.primed = self.last_scan.is_some();
        self.last_scan = Some(now);
        self.candidates = candidates;
        self.engine_ns = engine_ns;
        self.usage = usage;
    }
}

fn all_pids(proc_root: &Path) -> Vec<u32> {
    fs::read_dir(proc_root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .collect()
}

/// The DRM clients of one process on the given cards: `(device position,
/// client id, figures)`. `None` when the process has no DRM file open or
/// cannot be read (another user's process, without privileges).
fn scan_pid(proc_root: &Path, pid: u32, slots: &[String]) -> Option<Vec<(usize, u64, ClientInfo)>> {
    let base = proc_root.join(pid.to_string());
    let mut clients = Vec::new();
    let mut seen = HashSet::new();
    let mut holds_drm = false;
    for entry in fs::read_dir(base.join("fd")).ok()?.flatten() {
        // The link target tells a DRM node from the hundreds of other files a
        // process holds, without opening anything.
        let Ok(target) = fs::read_link(entry.path()) else {
            continue;
        };
        if !target.starts_with("/dev/dri") {
            continue;
        }
        holds_drm = true;
        let fd = entry.file_name();
        let Some(info) = fs::read_to_string(base.join("fdinfo").join(&fd))
            .ok()
            .as_deref()
            .and_then(parse_fdinfo)
        else {
            continue;
        };
        let device = match info.slot.as_deref() {
            Some(slot) => slots.iter().position(|known| known == slot),
            // Kernels older than the `drm-pdev` key: unambiguous with one card.
            None => (slots.len() == 1).then_some(0),
        };
        let Some(device) = device else {
            continue;
        };
        // One client reached through duplicated descriptors is counted once.
        // Without a client id every descriptor stands for itself.
        let client_id = info.client_id.unwrap_or_else(|| {
            let fd: u64 = fd.to_str().and_then(|fd| fd.parse().ok()).unwrap_or(0);
            u64::MAX - fd
        });
        if seen.insert((device, client_id)) {
            clients.push((device, client_id, info));
        }
    }
    holds_drm.then_some(clients)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    /// A fixture `/sys/class/drm`, `/proc` and identifier tables in a
    /// temporary folder that is removed when the fixture is dropped.
    struct Fixture {
        root: PathBuf,
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let root =
                // nosemgrep: rust.lang.security.temp-dir -- test fixture folder with a unique name under the system temp dir, not a security decision
                std::env::temp_dir().join(format!("ztop-amd-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join("drm")).unwrap();
            fs::create_dir_all(root.join("proc")).unwrap();
            Self { root }
        }

        fn roots(&self) -> Roots {
            Roots {
                drm: self.root.join("drm"),
                proc: self.root.join("proc"),
                amdgpu_ids: vec![self.root.join("amdgpu.ids")],
                pci_ids: vec![self.root.join("pci.ids")],
            }
        }

        fn write(&self, path: &str, content: &str) {
            let path = self.root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }

        /// A card with the amdgpu driver, 8 GiB of VRAM and 16 GiB of GTT.
        fn card(&self, number: u32, slot: &str, device: &str) -> String {
            let dir = format!("drm/card{number}/device");
            self.write(&format!("{dir}/vendor"), "0x1002\n");
            self.write(&format!("{dir}/device"), &format!("{device}\n"));
            self.write(&format!("{dir}/revision"), "0xc1\n");
            self.write(
                &format!("{dir}/uevent"),
                &format!("DRIVER=amdgpu\nPCI_ID=1002:73BF\nPCI_SLOT_NAME={slot}\n"),
            );
            self.write(&format!("{dir}/gpu_busy_percent"), "37\n");
            self.write(&format!("{dir}/mem_info_vram_used"), "1073741824\n");
            self.write(&format!("{dir}/mem_info_vram_total"), "8589934592\n");
            self.write(&format!("{dir}/mem_info_gtt_used"), "536870912\n");
            self.write(&format!("{dir}/mem_info_gtt_total"), "17179869184\n");
            self.write(&format!("{dir}/power/runtime_status"), "active\n");
            self.write(&format!("{dir}/hwmon/hwmon3/temp1_input"), "61500\n");
            self.write(&format!("{dir}/hwmon/hwmon3/power1_average"), "142360000\n");
            dir
        }

        /// A process with one DRM file per `(fd, fdinfo)` and one plain file.
        fn process(&self, pid: u32, clients: &[(u32, &str)]) {
            let base = self.root.join(format!("proc/{pid}"));
            let _ = fs::remove_dir_all(&base);
            fs::create_dir_all(base.join("fd")).unwrap();
            fs::create_dir_all(base.join("fdinfo")).unwrap();
            symlink("/dev/null", base.join("fd/0")).unwrap();
            fs::write(base.join("fdinfo/0"), "pos:\t0\nflags:\t02\n").unwrap();
            for (fd, fdinfo) in clients {
                symlink("/dev/dri/renderD128", base.join(format!("fd/{fd}"))).unwrap();
                fs::write(base.join(format!("fdinfo/{fd}")), fdinfo).unwrap();
            }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn fdinfo(slot: &str, client: u64, vram_kib: u64, gtt_kib: u64, gfx_ns: u64) -> String {
        format!(
            "pos:\t0\nflags:\t02100002\ndrm-driver:\tamdgpu\ndrm-client-id:\t{client}\n\
             drm-pdev:\t{slot}\ndrm-total-vram:\t999999 KiB\ndrm-memory-vram:\t{vram_kib} KiB\n\
             drm-memory-gtt: \t{gtt_kib} KiB\ndrm-engine-gfx:\t{gfx_ns} ns\n\
             drm-engine-compute:\t0 ns\ndrm-engine-capacity-gfx:\t1\n"
        )
    }

    #[test]
    fn discrete_card_reports_load_dedicated_memory_temperature_and_power() {
        let fx = Fixture::new("discrete");
        fx.card(0, "0000:03:00.0", "0x73bf");
        fx.write(
            "amdgpu.ids",
            "# header\n1.0.0\n73BF,\tC1,\tAMD Radeon RX 6800 XT\n",
        );
        // Connector entries and other vendors' cards are not AMD cards.
        fx.write("drm/card0-DP-1/status", "connected\n");
        fx.write("drm/card1/device/vendor", "0x10de\n");

        let mut probe = AmdProbe::init_at(&fx.roots(), 2, true, false).unwrap();
        let snaps = probe.poll_at(Instant::now()).unwrap();

        assert_eq!(snaps.len(), 1);
        let gpu = &snaps[0];
        assert_eq!(gpu.index, 2, "AMD panels follow the NVIDIA ones");
        assert_eq!(gpu.id, "pci-0000:03:00.0");
        assert_eq!(gpu.name, "AMD Radeon RX 6800 XT");
        assert_eq!(gpu.vendor, GpuVendor::Amd);
        assert_eq!(gpu.util_pct, Some(37));
        assert_eq!(gpu.temp_c, Some(62), "61.5 °C rounds to the nearest degree");
        assert_eq!(gpu.power_w, Some(142.4));
        assert!(!gpu.unified_memory);
        assert_eq!(gpu.vram_used_bytes, 1 << 30);
        assert_eq!(gpu.vram_total_bytes, 8 << 30);
        assert_eq!(gpu.shared_used_bytes, Some(512 << 20));
        assert_eq!(gpu.shared_total_bytes, Some(16 << 30));
    }

    #[test]
    fn integrated_gpu_reports_the_carve_out_as_vram_and_borrowed_ram_apart() {
        let fx = Fixture::new("unified");
        let dir = fx.card(0, "0000:95:00.0", "0x1586");
        fx.write(&format!("{dir}/uma/carveout"), "3\n");
        fx.write(
            "proc/cpuinfo",
            "processor\t: 0\nmodel name\t: AMD Ryzen AI Max+ 395 w/ Radeon 8060S\n",
        );
        fx.write(
            "pci.ids",
            "1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t1586  Strix Halo [Radeon Graphics]\n",
        );
        fx.process(42, &[(5, &fdinfo("0000:95:00.0", 7, 2048, 1024, 0))]);

        let mut probe = AmdProbe::init_at(&fx.roots(), 0, true, false).unwrap();
        let snaps = probe.poll_at(Instant::now()).unwrap();

        let gpu = &snaps[0];
        assert_eq!(gpu.name, "AMD Radeon 8060S", "the processor names its GPU");
        assert!(gpu.unified_memory);
        // RAM the GPU may borrow is RAM: it is never added to the VRAM row,
        // so RAM plus VRAM cannot exceed the memory the machine has.
        assert_eq!(gpu.vram_used_bytes, 1 << 30);
        assert_eq!(gpu.vram_total_bytes, 8 << 30);
        assert_eq!(gpu.shared_used_bytes, Some(512 << 20));
        assert_eq!(gpu.shared_total_bytes, Some(16 << 30));
        assert_eq!(gpu.per_pid[&42].vram_bytes, 2048 << 10);
    }

    #[test]
    fn vddnb_rail_marks_an_integrated_gpu_on_kernels_without_the_uma_folder() {
        let fx = Fixture::new("vddnb");
        let dir = fx.card(0, "0000:04:00.0", "0x15bf");
        fx.write(&format!("{dir}/hwmon/hwmon3/in1_label"), "vddnb\n");
        let mut probe = AmdProbe::init_at(&fx.roots(), 0, false, false).unwrap();
        assert!(probe.poll_at(Instant::now()).unwrap()[0].unified_memory);
    }

    #[test]
    fn name_falls_back_to_the_pci_database_then_to_the_pci_identifier() {
        let fx = Fixture::new("names");
        fx.card(0, "0000:03:00.0", "0x7480");
        fx.write(
            "pci.ids",
            "1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\
             \t7480  Navi 33 [Radeon RX 7600]\n\
             \t\t1da2 e452  subsystem line\n\
             1003  ULSI Systems\n\
             \t7480  Wrong vendor\n",
        );
        let probe = AmdProbe::init_at(&fx.roots(), 0, false, false).unwrap();
        assert_eq!(probe.devices[0].name, "AMD Navi 33 [Radeon RX 7600]");

        fs::remove_file(fx.root.join("pci.ids")).unwrap();
        let probe = AmdProbe::init_at(&fx.roots(), 0, false, false).unwrap();
        assert_eq!(probe.devices[0].name, "AMD Radeon [1002:7480]");

        assert_eq!(
            sanitize_name("AMD\x1b[31m Radeon\n"),
            "AMD[31m Radeon",
            "control characters never reach the terminal"
        );
    }

    #[test]
    fn suspended_card_is_not_woken_and_reports_idle() {
        let fx = Fixture::new("asleep");
        let dir = fx.card(0, "0000:03:00.0", "0x73bf");
        fx.write(&format!("{dir}/power/runtime_status"), "suspended\n");
        let mut probe = AmdProbe::init_at(&fx.roots(), 0, false, false).unwrap();
        // Reading these would wake the card; the test fails if they are read
        // because they no longer exist.
        fs::remove_file(fx.root.join(format!("{dir}/gpu_busy_percent"))).unwrap();
        fs::remove_dir_all(fx.root.join(format!("{dir}/hwmon"))).unwrap();
        fs::create_dir_all(fx.root.join(format!("{dir}/hwmon/hwmon3"))).unwrap();

        let gpu = &probe.poll_at(Instant::now()).unwrap()[0];
        assert_eq!(gpu.util_pct, Some(0));
        assert_eq!(gpu.temp_c, None);
        assert_eq!(gpu.power_w, None);
        assert_eq!(gpu.vram_total_bytes, 8 << 30);
    }

    #[test]
    fn unbound_and_sensorless_legacy_cards_are_skipped_and_no_card_is_an_error() {
        let fx = Fixture::new("none");
        assert!(AmdProbe::init_at(&fx.roots(), 0, true, false).is_err());

        // An AMD card that no driver has claimed.
        fx.write("drm/card0/device/vendor", "0x1002\n");
        fx.write("drm/card0/device/uevent", "PCI_SLOT_NAME=0000:01:00.0\n");
        // A legacy card without a temperature sensor.
        fx.write("drm/card1/device/vendor", "0x1002\n");
        fx.write("drm/card1/device/uevent", "DRIVER=radeon\n");
        assert!(AmdProbe::init_at(&fx.roots(), 0, true, false).is_err());
    }

    #[test]
    fn legacy_radeon_driver_reports_temperature_only() {
        let fx = Fixture::new("legacy");
        fx.write("drm/card0/device/vendor", "0x1002\n");
        fx.write("drm/card0/device/device", "0x6779\n");
        fx.write(
            "drm/card0/device/uevent",
            "DRIVER=radeon\nPCI_SLOT_NAME=0000:01:00.0\n",
        );
        fx.write("drm/card0/device/hwmon/hwmon1/temp1_input", "48000\n");
        let mut probe = AmdProbe::init_at(&fx.roots(), 0, true, false).unwrap();
        let gpu = &probe.poll_at(Instant::now()).unwrap()[0];
        assert_eq!(gpu.temp_c, Some(48));
        assert_eq!(gpu.util_pct, None);
        assert_eq!(gpu.vram_total_bytes, 0);
    }

    #[test]
    fn a_card_that_stops_answering_fails_alone() {
        let fx = Fixture::new("partial");
        let lost = fx.card(0, "0000:03:00.0", "0x73bf");
        fx.card(1, "0000:07:00.0", "0x7480");
        let mut probe = AmdProbe::init_at(&fx.roots(), 0, false, false).unwrap();
        assert_eq!(probe.poll_at(Instant::now()).unwrap().len(), 2);

        fs::remove_file(fx.root.join(format!("{lost}/mem_info_vram_used"))).unwrap();
        let snaps = probe.poll_at(Instant::now()).unwrap();
        assert_eq!(snaps.len(), 1);
        assert_eq!(snaps[0].id, "pci-0000:07:00.0");
        assert_eq!(snaps[0].index, 1);
    }

    #[test]
    fn process_memory_counts_each_client_once_and_goes_to_its_own_card() {
        let fx = Fixture::new("clients");
        fx.card(0, "0000:03:00.0", "0x73bf");
        fx.card(1, "0000:07:00.0", "0x7480");
        fx.process(
            100,
            &[
                (4, &fdinfo("0000:03:00.0", 11, 1000, 50, 0)),
                // The same client through a duplicated descriptor.
                (5, &fdinfo("0000:03:00.0", 11, 1000, 50, 0)),
                (6, &fdinfo("0000:03:00.0", 12, 24, 0, 0)),
                (7, &fdinfo("0000:07:00.0", 3, 300, 0, 0)),
                // A card this backend does not own.
                (8, &fdinfo("0000:00:02.0", 9, 7777, 0, 0)),
            ],
        );
        fx.process(200, &[]);

        let mut probe = AmdProbe::init_at(&fx.roots(), 0, true, false).unwrap();
        let snaps = probe.poll_at(Instant::now()).unwrap();

        assert_eq!(snaps[0].per_pid.len(), 1);
        assert_eq!(
            snaps[0].per_pid[&100].vram_bytes,
            1024 << 10,
            "dedicated memory only"
        );
        assert_eq!(snaps[0].per_pid[&100].util_pct, None, "no delta yet");
        assert_eq!(snaps[1].per_pid[&100].vram_bytes, 300 << 10);
        assert!(!snaps[1].per_pid.contains_key(&200));
    }

    #[test]
    fn process_gpu_percent_is_engine_time_over_wall_time() {
        let fx = Fixture::new("engines");
        fx.card(0, "0000:03:00.0", "0x73bf");
        let slot = "0000:03:00.0";
        fx.process(100, &[(4, &fdinfo(slot, 11, 0, 0, 1_000_000_000))]);
        let mut probe = AmdProbe::init_at(&fx.roots(), 0, true, false).unwrap();
        let start = Instant::now();
        probe.poll_at(start).unwrap();

        // 125 ms of rendering in 250 ms.
        fx.process(100, &[(4, &fdinfo(slot, 11, 0, 0, 1_125_000_000))]);
        let snaps = probe.poll_at(start + Duration::from_millis(250)).unwrap();
        assert_eq!(snaps[0].per_pid[&100].util_pct, Some(50));

        // Within the one-second cadence the last figures are kept.
        fx.process(100, &[(4, &fdinfo(slot, 11, 0, 0, 9_000_000_000))]);
        let snaps = probe.poll_at(start + Duration::from_millis(500)).unwrap();
        assert_eq!(snaps[0].per_pid[&100].util_pct, Some(50));

        // A second later: more engine time than wall time is capped, and a
        // process that started meanwhile is found only by the next search.
        fx.process(300, &[(4, &fdinfo(slot, 20, 64, 0, 0))]);
        let snaps = probe.poll_at(start + Duration::from_millis(1250)).unwrap();
        assert_eq!(snaps[0].per_pid[&100].util_pct, Some(100));
        assert!(!snaps[0].per_pid.contains_key(&300));

        // The process exits; a counter that went backwards counts as idle.
        fs::remove_dir_all(fx.root.join("proc/100")).unwrap();
        let snaps = probe.poll_at(start + Duration::from_millis(5250)).unwrap();
        assert!(!snaps[0].per_pid.contains_key(&100));
        assert_eq!(snaps[0].per_pid[&300].vram_bytes, 64 << 10);
        assert_eq!(snaps[0].per_pid[&300].util_pct, None);
    }

    #[test]
    fn per_process_accounting_can_be_disabled() {
        let fx = Fixture::new("nopid");
        fx.card(0, "0000:03:00.0", "0x73bf");
        fx.process(100, &[(4, &fdinfo("0000:03:00.0", 11, 1000, 0, 0))]);
        let mut probe = AmdProbe::init_at(&fx.roots(), 0, false, false).unwrap();
        assert!(probe.poll_at(Instant::now()).unwrap()[0].per_pid.is_empty());
    }

    #[test]
    fn fdinfo_parsing_handles_generic_keys_units_and_other_files() {
        assert_eq!(parse_fdinfo("pos:\t0\nflags:\t02\nmnt_id:\t31\n"), None);

        // A kernel that prints only the generic keys, without a client id.
        let info = parse_fdinfo(
            "drm-driver:\tamdgpu\ndrm-total-vram:\t9 MiB\ndrm-resident-vram:\t4 MiB\n\
             drm-resident-gtt:\t4096\ndrm-engine-dec:\t77 ns\ndrm-engine-enc:\tbroken\n",
        )
        .unwrap();
        assert_eq!(info.slot, None);
        assert_eq!(info.client_id, None);
        assert_eq!(info.vram_bytes, 4 << 20, "resident wins over total");
        assert_eq!(info.shared_bytes, 4096);
        assert_eq!(info.engines, vec![("dec".to_owned(), 77)]);

        assert_eq!(parse_size("1 GiB"), Some(1 << 30));
        assert_eq!(parse_size("12 parsecs"), None);
        assert_eq!(parse_size(""), None);
    }

    #[test]
    fn identifier_tables_match_device_and_revision_exactly() {
        let table = "# device_id,\trevision_id,\tproduct_name\n1.0.0\n\
                     15BF,\tC1,\tAMD Radeon 780M Graphics\n15BF,\tC2,\tAMD Radeon 760M Graphics\n";
        assert_eq!(
            amdgpu_ids_name(table, 0x15bf, 0xc2).as_deref(),
            Some("AMD Radeon 760M Graphics")
        );
        assert_eq!(amdgpu_ids_name(table, 0x15bf, 0x00), None);
        assert_eq!(
            cpu_graphics_name("model name\t: AMD Ryzen 7 7840U w/ Radeon  780M Graphics\n")
                .as_deref(),
            Some("AMD Radeon  780M Graphics")
        );
        assert_eq!(cpu_graphics_name("model name\t: AMD EPYC 9654\n"), None);
        assert!(valid_slot("0000:95:00.0"));
        assert!(!valid_slot("../0000:95:00.0"));
        assert!(!valid_slot(""));
    }
}
