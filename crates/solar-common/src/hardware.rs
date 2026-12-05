use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum PerformanceTier {
    #[default]
    Balanced,
    Legacy,
    Ultra,
}

impl PerformanceTier {
    pub fn name_tr(&self) -> &'static str {
        match self {
            Self::Legacy => "Hafif / Eski Donanım (Legacy)",
            Self::Balanced => "Dengeli (Balanced)",
            Self::Ultra => "Yüksek Performans & Cam Blur (Ultra)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HardwareInfo {
    pub gpu_vendor: String,
    pub gpu_devices: Vec<String>,
    pub total_ram_mb: u64,
    pub cpu_cores: usize,
    pub on_battery: bool,
    pub recommended_tier: PerformanceTier,
    #[serde(default)]
    pub is_virtual_gpu: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HardwareTuningProfile {
    pub tier: PerformanceTier,
    pub blur_enabled: bool,
    pub shadows_enabled: bool,
    pub animation_duration_ms: u32,
    pub opacity: f64,
    #[serde(default = "default_true")]
    pub watchdog_enabled: bool,
    #[serde(default = "default_true")]
    pub idle_throttling_enabled: bool,
    #[serde(default = "default_true")]
    pub oom_shield_enabled: bool,
}

impl Default for HardwareTuningProfile {
    fn default() -> Self {
        Self::for_tier(PerformanceTier::Balanced)
    }
}

impl HardwareTuningProfile {
    pub fn for_tier(tier: PerformanceTier) -> Self {
        match tier {
            PerformanceTier::Legacy => Self {
                tier,
                blur_enabled: false,
                shadows_enabled: false,
                animation_duration_ms: 0,
                opacity: 0.96,
                watchdog_enabled: true,
                idle_throttling_enabled: true,
                oom_shield_enabled: true,
            },
            PerformanceTier::Balanced => Self {
                tier,
                blur_enabled: true,
                shadows_enabled: true,
                animation_duration_ms: 150,
                opacity: 0.82,
                watchdog_enabled: true,
                idle_throttling_enabled: true,
                oom_shield_enabled: true,
            },
            PerformanceTier::Ultra => Self {
                tier,
                blur_enabled: true,
                shadows_enabled: true,
                animation_duration_ms: 250,
                opacity: 0.72,
                watchdog_enabled: true,
                idle_throttling_enabled: true,
                oom_shield_enabled: true,
            },
        }
    }

    pub fn config_path() -> PathBuf {
        crate::paths::get_solar_config_dir().join("performance.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(p) = serde_json::from_str::<Self>(&content) {
                return p;
            }
        }
        let detected = HardwareDetector::detect();
        let default_profile = Self::for_tier(detected.recommended_tier);
        let _ = default_profile.save();
        default_profile
    }

    pub fn save(&self) -> Result<(), std::io::Error> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let content = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        fs::write(&path, content)
    }
}

pub struct HardwareDetector;

/// Ergonomic public alias for HardwareDetector::detect()
pub fn detect_hardware() -> HardwareInfo {
    HardwareDetector::detect()
}

impl HardwareDetector {
    /// Ergonomic alias matching detect_hardware() naming
    pub fn detect_hardware() -> HardwareInfo {
        Self::detect()
    }

    /// Classifies a PCI vendor ID string (with or without '0x' prefix, case-insensitive)
    /// into a vendor brand name, a flag indicating if it is a virtualized/emulated GPU,
    /// and a flag indicating if it is a discrete physical GPU.
    pub fn classify_pci_vendor(vendor_hex: &str) -> (&'static str, bool, bool) {
        let clean = vendor_hex.trim().to_lowercase();
        let stripped = clean.strip_prefix("0x").unwrap_or(&clean);

        match stripped {
            // Virtualized & Emulated GPUs
            "1af4" => ("VirtIO-GPU", true, false),
            "1234" => ("QEMU Standard VGA", true, false),
            "15ad" => ("VMware SVGA", true, false),
            "80ee" => ("VirtualBox Graphics", true, false),
            "1b36" => ("QXL Paravirtual GPU", true, false),
            "1013" => ("Cirrus Logic (QEMU)", true, false),
            "1414" => ("Microsoft Hyper-V Video", true, false),

            // Physical Hardware GPUs
            "8086" => ("Intel", false, false),
            "10de" => ("NVIDIA", false, true),
            "1002" => ("AMD Radeon", false, true),

            _ => ("Generic GPU", false, false),
        }
    }

    /// Evaluates if a DRM driver symlink points to a virtualized driver
    pub fn is_virtual_driver(driver_path: &Path) -> bool {
        if let Ok(target) = fs::read_link(driver_path) {
            let target_str = target.to_string_lossy().to_lowercase();
            if target_str.contains("virtio")
                || target_str.contains("vmwgfx")
                || target_str.contains("bochs")
                || target_str.contains("qxl")
                || target_str.contains("vboxvideo")
            {
                return true;
            }
        }
        false
    }

    /// Checks environment variables for forced software rasterization (e.g. llvmpipe, softpipe, swrast)
    pub fn is_software_rasterizer() -> bool {
        if let Ok(val) = std::env::var("LIBGL_ALWAYS_SOFTWARE") {
            if val == "1" || val.eq_ignore_ascii_case("true") {
                return true;
            }
        }
        if let Ok(val) = std::env::var("GALLIUM_DRIVER") {
            let lower = val.to_lowercase();
            if lower.contains("llvmpipe") || lower.contains("softpipe") || lower.contains("swrast") {
                return true;
            }
        }
        if let Ok(val) = std::env::var("MESA_LOADER_DRIVER_OVERRIDE") {
            let lower = val.to_lowercase();
            if lower.contains("llvmpipe") || lower.contains("softpipe") || lower.contains("swrast") {
                return true;
            }
        }
        false
    }

    /// Detects hypervisor presence via DMI sysfs tables, /sys/hypervisor, or /proc/cpuinfo
    pub fn detect_hypervisor() -> bool {
        let dmi_paths = [
            "/sys/class/dmi/id/product_name",
            "/sys/class/dmi/id/sys_vendor",
            "/sys/class/dmi/id/bios_vendor",
            "/sys/class/dmi/id/board_vendor",
        ];

        for path in &dmi_paths {
            if let Ok(content) = fs::read_to_string(path) {
                let s = content.trim().to_lowercase();
                if s.contains("qemu")
                    || s.contains("kvm")
                    || s.contains("virtualbox")
                    || s.contains("vmware")
                    || s.contains("bochs")
                    || s.contains("xen")
                    || s.contains("hyper-v")
                    || s.contains("bhyve")
                    || s.contains("parallels")
                {
                    return true;
                }
            }
        }

        if let Ok(content) = fs::read_to_string("/sys/hypervisor/type") {
            if !content.trim().is_empty() {
                return true;
            }
        }

        if let Ok(cpuinfo) = fs::read_to_string("/proc/cpuinfo") {
            for line in cpuinfo.lines() {
                if (line.starts_with("flags") || line.starts_with("Features"))
                    && line.contains("hypervisor")
                {
                    return true;
                }
            }
        }

        false
    }

    /// Pure function calculating recommended PerformanceTier based on hardware attributes.
    /// Virtualized GPUs and software rasterizers ALWAYS map to PerformanceTier::Legacy
    /// to eliminate shader starvation and compositor micro-stutters.
    pub fn calculate_recommended_tier(
        is_virtual: bool,
        is_hypervisor: bool,
        has_discrete_gpu: bool,
        gpu_vendor: &str,
        total_ram_mb: u64,
        on_battery: bool,
    ) -> PerformanceTier {
        let is_software_or_virtual = is_virtual
            || (is_hypervisor && !has_discrete_gpu && !gpu_vendor.contains("NVIDIA") && !gpu_vendor.contains("AMD"))
            || gpu_vendor.contains("VirtIO")
            || gpu_vendor.contains("QEMU")
            || gpu_vendor.contains("Bochs")
            || gpu_vendor.contains("VMware")
            || gpu_vendor.contains("VirtualBox")
            || gpu_vendor.contains("QXL")
            || gpu_vendor.contains("llvmpipe")
            || gpu_vendor.contains("Software")
            || gpu_vendor.contains("software rasterizer")
            || gpu_vendor.contains("softpipe")
            || gpu_vendor.contains("swrast");

        if is_software_or_virtual || total_ram_mb <= 4096 {
            PerformanceTier::Legacy
        } else if on_battery {
            PerformanceTier::Balanced
        } else if (has_discrete_gpu
            || gpu_vendor.contains("NVIDIA")
            || gpu_vendor.contains("AMD"))
            && total_ram_mb >= 12000
        {
            PerformanceTier::Ultra
        } else {
            PerformanceTier::Balanced
        }
    }

    /// Helper for testing and direct profile classification from PCI vendor hex and system attributes
    pub fn classify_profile(
        pci_vendor_hex: &str,
        ram_mb: u64,
        is_battery: bool,
    ) -> (String, PerformanceTier, bool, HardwareTuningProfile) {
        let (vendor_name, is_virt, dgpu) = Self::classify_pci_vendor(pci_vendor_hex);
        let tier = Self::calculate_recommended_tier(
            is_virt,
            false,
            dgpu,
            vendor_name,
            ram_mb,
            is_battery,
        );
        let profile = HardwareTuningProfile::for_tier(tier);
        (vendor_name.to_string(), tier, is_virt, profile)
    }

    pub fn detect() -> HardwareInfo {
        let (gpu_vendor, gpu_devices, has_discrete_gpu, mut is_virtual_gpu) = Self::detect_gpus();
        let is_hypervisor = Self::detect_hypervisor();
        if is_hypervisor && !has_discrete_gpu && !gpu_vendor.contains("NVIDIA") && !gpu_vendor.contains("AMD") {
            is_virtual_gpu = true;
        }

        let total_ram_mb = Self::detect_ram_mb();
        let cpu_cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let on_battery = Self::detect_on_battery();

        let recommended_tier = Self::calculate_recommended_tier(
            is_virtual_gpu,
            is_hypervisor,
            has_discrete_gpu,
            &gpu_vendor,
            total_ram_mb,
            on_battery,
        );

        HardwareInfo {
            gpu_vendor,
            gpu_devices,
            total_ram_mb,
            cpu_cores,
            on_battery,
            recommended_tier,
            is_virtual_gpu,
        }
    }

    fn detect_gpus() -> (String, Vec<String>, bool, bool) {
        let mut devices = Vec::new();
        let mut vendors = Vec::new();
        let mut has_dgpu = false;
        let mut is_virtual = false;

        let drm_dir = Path::new("/sys/class/drm");
        if let Ok(entries) = fs::read_dir(drm_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("card") && !name.contains('-') {
                    // Primary GPU card directory
                    let vendor_path = entry.path().join("device/vendor");
                    let mut card_vendor = "Generic GPU";
                    let mut card_is_virt = false;

                    if let Ok(v_str) = fs::read_to_string(&vendor_path) {
                        let (v_name, is_virt, dgpu) = Self::classify_pci_vendor(&v_str);
                        card_vendor = v_name;
                        if is_virt {
                            card_is_virt = true;
                            is_virtual = true;
                        }
                        if dgpu {
                            has_dgpu = true;
                        }
                    }

                    // Check device driver symlink for additional virtual GPU confirmation
                    let driver_path = entry.path().join("device/driver");
                    if Self::is_virtual_driver(&driver_path) {
                        card_is_virt = true;
                        is_virtual = true;
                        if card_vendor == "Generic GPU" {
                            card_vendor = "VirtIO-GPU";
                        }
                    }

                    vendors.push(card_vendor.to_string());
                    let desc = if card_is_virt {
                        format!("{}: {} (Virtual)", name, card_vendor)
                    } else {
                        format!("{}: {}", name, card_vendor)
                    };
                    devices.push(desc);
                }
            }
        }

        // Check if software rasterizer environment is forced
        if Self::is_software_rasterizer() {
            is_virtual = true;
            if vendors.is_empty() {
                vendors.push("Mesa llvmpipe (Software Rasterizer)".to_string());
                devices.push("swrast: llvmpipe".to_string());
            }
        }

        let vendor_str = if vendors.is_empty() {
            "Bilinmeyen / Tümleşik".to_string()
        } else {
            vendors.join(" + ")
        };

        (vendor_str, devices, has_dgpu, is_virtual)
    }

    fn detect_ram_mb() -> u64 {
        if let Ok(meminfo) = fs::read_to_string("/proc/meminfo") {
            for line in meminfo.lines() {
                if line.starts_with("MemTotal:") {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 2 {
                        if let Ok(kb) = parts[1].parse::<u64>() {
                            return kb / 1024;
                        }
                    }
                }
            }
        }
        8192
    }

    fn detect_on_battery() -> bool {
        let ps_dir = Path::new("/sys/class/power_supply");
        if let Ok(entries) = fs::read_dir(ps_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("BAT") {
                    let status_path = entry.path().join("status");
                    if let Ok(status) = fs::read_to_string(status_path) {
                        let s = status.trim().to_lowercase();
                        if s == "discharging" {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hardware_detector() {
        let hw = HardwareDetector::detect();
        assert!(hw.cpu_cores >= 1);
        assert!(hw.total_ram_mb > 0);
    }

    #[test]
    fn test_performance_profile() {
        let p_ultra = HardwareTuningProfile::for_tier(PerformanceTier::Ultra);
        assert!(p_ultra.blur_enabled);
        assert!(p_ultra.shadows_enabled);

        let p_legacy = HardwareTuningProfile::for_tier(PerformanceTier::Legacy);
        assert!(!p_legacy.blur_enabled);
        assert!(!p_legacy.shadows_enabled);
        assert_eq!(p_legacy.animation_duration_ms, 0);
    }

    #[test]
    fn test_classify_virtio_gpu() {
        let (name, is_virt, dgpu) = HardwareDetector::classify_pci_vendor("0x1af4");
        assert_eq!(name, "VirtIO-GPU");
        assert!(is_virt);
        assert!(!dgpu);

        let (name_upper, is_virt_upper, _) = HardwareDetector::classify_pci_vendor("0X1AF4");
        assert_eq!(name_upper, "VirtIO-GPU");
        assert!(is_virt_upper);

        let (name_raw, is_virt_raw, _) = HardwareDetector::classify_pci_vendor("1af4");
        assert_eq!(name_raw, "VirtIO-GPU");
        assert!(is_virt_raw);
    }

    #[test]
    fn test_classify_virtual_gpus() {
        let (qemu_name, qemu_virt, _) = HardwareDetector::classify_pci_vendor("0x1234");
        assert_eq!(qemu_name, "QEMU Standard VGA");
        assert!(qemu_virt);

        let (vmw_name, vmw_virt, _) = HardwareDetector::classify_pci_vendor("0x15ad");
        assert_eq!(vmw_name, "VMware SVGA");
        assert!(vmw_virt);

        let (vbox_name, vbox_virt, _) = HardwareDetector::classify_pci_vendor("0x80ee");
        assert_eq!(vbox_name, "VirtualBox Graphics");
        assert!(vbox_virt);

        let (qxl_name, qxl_virt, _) = HardwareDetector::classify_pci_vendor("0x1b36");
        assert_eq!(qxl_name, "QXL Paravirtual GPU");
        assert!(qxl_virt);

        let (cirrus_name, cirrus_virt, _) = HardwareDetector::classify_pci_vendor("0x1013");
        assert_eq!(cirrus_name, "Cirrus Logic (QEMU)");
        assert!(cirrus_virt);

        let (hv_name, hv_virt, _) = HardwareDetector::classify_pci_vendor("0x1414");
        assert_eq!(hv_name, "Microsoft Hyper-V Video");
        assert!(hv_virt);
    }

    #[test]
    fn test_classify_physical_gpus() {
        let (intel_name, intel_virt, intel_dgpu) = HardwareDetector::classify_pci_vendor("0x8086");
        assert_eq!(intel_name, "Intel");
        assert!(!intel_virt);
        assert!(!intel_dgpu);

        let (nv_name, nv_virt, nv_dgpu) = HardwareDetector::classify_pci_vendor("0x10de");
        assert_eq!(nv_name, "NVIDIA");
        assert!(!nv_virt);
        assert!(nv_dgpu);

        let (amd_name, amd_virt, amd_dgpu) = HardwareDetector::classify_pci_vendor("0x1002");
        assert_eq!(amd_name, "AMD Radeon");
        assert!(!amd_virt);
        assert!(amd_dgpu);
    }

    #[test]
    fn test_virtio_maps_to_legacy_regardless_of_ram_and_battery() {
        // High RAM (8GB and 16GB) on VirtIO must still be Legacy tier
        let (name, tier, is_virt, profile) = HardwareDetector::classify_profile("0x1af4", 8192, false);
        assert_eq!(name, "VirtIO-GPU");
        assert_eq!(tier, PerformanceTier::Legacy);
        assert!(is_virt);
        assert!(!profile.blur_enabled);
        assert!(!profile.shadows_enabled);
        assert_eq!(profile.animation_duration_ms, 0);

        // Under battery condition, VirtIO must remain Legacy (not Balanced)
        let (_, tier_bat, _, profile_bat) = HardwareDetector::classify_profile("0x1af4", 8192, true);
        assert_eq!(tier_bat, PerformanceTier::Legacy);
        assert!(!profile_bat.blur_enabled);
        assert!(!profile_bat.shadows_enabled);
        assert_eq!(profile_bat.animation_duration_ms, 0);
    }

    #[test]
    fn test_qemu_standard_vga_maps_to_legacy() {
        let (name, tier, is_virt, profile) = HardwareDetector::classify_profile("0x1234", 8192, false);
        assert_eq!(name, "QEMU Standard VGA");
        assert_eq!(tier, PerformanceTier::Legacy);
        assert!(is_virt);
        assert!(!profile.blur_enabled);
    }

    #[test]
    fn test_vmware_maps_to_legacy() {
        let (name, tier, is_virt, profile) = HardwareDetector::classify_profile("0x15ad", 8192, false);
        assert_eq!(name, "VMware SVGA");
        assert_eq!(tier, PerformanceTier::Legacy);
        assert!(is_virt);
        assert!(!profile.blur_enabled);
    }

    #[test]
    fn test_llvmpipe_and_software_rasterizers_map_to_legacy() {
        let tier1 = HardwareDetector::calculate_recommended_tier(
            false, false, false, "llvmpipe (LLVM 17.0.6)", 16384, false,
        );
        assert_eq!(tier1, PerformanceTier::Legacy);

        let tier2 = HardwareDetector::calculate_recommended_tier(
            false, false, false, "Mesa software rasterizer", 16384, false,
        );
        assert_eq!(tier2, PerformanceTier::Legacy);

        let tier3 = HardwareDetector::calculate_recommended_tier(
            false, false, false, "softpipe", 16384, false,
        );
        assert_eq!(tier3, PerformanceTier::Legacy);
    }

    #[test]
    fn test_physical_gpu_tier_mapping() {
        // Intel with 8GB RAM on AC -> Balanced
        let (intel_name, intel_tier, _, intel_prof) = HardwareDetector::classify_profile("0x8086", 8192, false);
        assert_eq!(intel_name, "Intel");
        assert_eq!(intel_tier, PerformanceTier::Balanced);
        assert!(intel_prof.blur_enabled);

        // Intel with low RAM (<=4GB) -> Legacy
        let (_, intel_low_tier, _, intel_low_prof) = HardwareDetector::classify_profile("0x8086", 4096, false);
        assert_eq!(intel_low_tier, PerformanceTier::Legacy);
        assert!(!intel_low_prof.blur_enabled);

        // NVIDIA with 16GB RAM on AC -> Ultra
        let (nv_name, nv_tier, _, nv_prof) = HardwareDetector::classify_profile("0x10de", 16384, false);
        assert_eq!(nv_name, "NVIDIA");
        assert_eq!(nv_tier, PerformanceTier::Ultra);
        assert!(nv_prof.blur_enabled);

        // NVIDIA on battery -> Balanced
        let (_, nv_bat_tier, _, _) = HardwareDetector::classify_profile("0x10de", 16384, true);
        assert_eq!(nv_bat_tier, PerformanceTier::Balanced);
    }

    #[test]
    fn test_unknown_vendor_boundaries() {
        // Unknown vendor with low RAM -> Legacy
        let (name1, tier1, _, _) = HardwareDetector::classify_profile("0xdeadbeef", 2048, false);
        assert_eq!(name1, "Generic GPU");
        assert_eq!(tier1, PerformanceTier::Legacy);

        // Whitespace vendor -> Generic GPU, Legacy on low RAM
        let (name2, tier2, _, _) = HardwareDetector::classify_profile("   ", 2048, false);
        assert_eq!(name2, "Generic GPU");
        assert_eq!(tier2, PerformanceTier::Legacy);
    }

    #[test]
    fn test_detect_hardware_helper() {
        let hw1 = HardwareDetector::detect();
        let hw2 = detect_hardware();
        assert_eq!(hw1.cpu_cores, hw2.cpu_cores);
        assert_eq!(hw1.total_ram_mb, hw2.total_ram_mb);
        assert_eq!(hw1.recommended_tier, hw2.recommended_tier);
    }
}

