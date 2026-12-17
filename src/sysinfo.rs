use crate::media::find_binary;
use crate::model::PerformanceTier;
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuVendor {
    Apple,
    Nvidia,
    Amd,
    Intel,
    Other,
}

#[derive(Debug, Clone)]
pub struct GpuInfo {
    pub name: String,
    pub vram_label: String,
    pub vendor: GpuVendor,
}

#[derive(Debug, Clone)]
pub struct HardwareEncoderInfo {
    pub name: String,
    pub ffmpeg_codec: String,
    pub kind_label: String,
    pub supported_formats: String,
    pub is_gpu: bool,
}

#[derive(Debug, Clone)]
pub struct SystemSpecs {
    pub os_name: String,
    pub cpu_name: String,
    pub cpu_cores: usize,
    pub cpu_ghz: Option<f64>,
    pub ram_gb: f64,
    pub ram_mhz: Option<u32>,
    pub ram_type: String,
    pub disk_free_gb: f64,
    pub gpus: Vec<GpuInfo>,
    pub encoders: Vec<HardwareEncoderInfo>,
    pub recommended_tier: PerformanceTier,
}

#[derive(Debug, Clone)]
pub struct SystemTelemetry {
    pub cpu_usage_pct: f32,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub ram_pressure_pct: f32,
    pub disk_free_gb: f64,
}

impl SystemSpecs {
    pub fn detect() -> Self {
        let cpu_cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);

        let (os_name, cpu_name, cpu_ghz, ram_gb, ram_mhz, ram_type, gpus) = detect_platform_hw();
        let encoders = detect_ffmpeg_encoders(&gpus);
        let disk_free_gb = detect_disk_free_gb();

        let has_gpu_enc = encoders.iter().any(|e| e.is_gpu);
        let recommended_tier = if ram_gb >= 15.5 && cpu_cores >= 8 && has_gpu_enc {
            PerformanceTier::Beefy
        } else if ram_gb <= 8.5 || (cpu_cores <= 4 && !has_gpu_enc) {
            PerformanceTier::LowEnd
        } else {
            PerformanceTier::Balanced
        };

        Self {
            os_name,
            cpu_name,
            cpu_cores,
            cpu_ghz,
            ram_gb,
            ram_mhz,
            ram_type,
            disk_free_gb,
            gpus,
            encoders,
            recommended_tier,
        }
    }
}

impl SystemTelemetry {
    pub fn sample(total_ram_gb: f64, cpu_cores: usize) -> Self {
        let ram_total_gb = total_ram_gb.max(1.0);
        let cpu_usage_pct = sample_cpu_pct(cpu_cores);
        let ram_used_gb = sample_ram_used_gb(ram_total_gb);
        let ram_pressure_pct = ((ram_used_gb / ram_total_gb) * 100.0).clamp(0.0, 100.0) as f32;
        let disk_free_gb = detect_disk_free_gb();
        Self {
            cpu_usage_pct,
            ram_used_gb,
            ram_total_gb,
            ram_pressure_pct,
            disk_free_gb,
        }
    }
}

fn detect_platform_hw() -> (
    String,
    String,
    Option<f64>,
    f64,
    Option<u32>,
    String,
    Vec<GpuInfo>,
) {
    #[cfg(target_os = "macos")]
    {
        let os_name = if cfg!(target_arch = "aarch64") {
            "macOS (Apple Silicon)".to_string()
        } else {
            "macOS (Intel)".to_string()
        };

        let cpu_name = run_cmd("sysctl", &["-n", "machdep.cpu.brand_string"])
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Apple Silicon CPU".to_string());

        let cpu_ghz = run_cmd("sysctl", &["-n", "hw.cpufrequency_max"])
            .or_else(|| run_cmd("sysctl", &["-n", "hw.cpufrequency"]))
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|&hz| hz > 0.0)
            .map(|hz| hz / 1_000_000_000.0)
            .or_else(|| estimate_apple_silicon_ghz(&cpu_name));

        let ram_bytes = run_cmd("sysctl", &["-n", "hw.memsize"])
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(8.0 * 1024.0 * 1024.0 * 1024.0);
        let ram_gb = ram_bytes / (1024.0 * 1024.0 * 1024.0);

        let mut ram_mhz = None;
        let mut ram_type = "Unified Memory".to_string();
        if let Some(mem_txt) = run_cmd("system_profiler", &["SPMemoryDataType"]) {
            for line in mem_txt.lines() {
                let l = line.trim();
                if l.starts_with("Type:") {
                    let t = l.trim_start_matches("Type:").trim();
                    if !t.is_empty() {
                        ram_type = t.to_string();
                    }
                } else if l.starts_with("Speed:") {
                    let digits: String = l
                        .trim_start_matches("Speed:")
                        .chars()
                        .take_while(|c| c.is_ascii_digit() || c.is_whitespace())
                        .collect();
                    if let Ok(mhz) = digits.trim().parse::<u32>() {
                        if mhz > 0 {
                            ram_mhz = Some(mhz);
                        }
                    }
                }
            }
        }
        if ram_mhz.is_none() && cpu_name.contains("Apple M") {
            ram_mhz = Some(6400); // LPDDR5 Unified Memory effective MT/s class
        }

        let mut gpus = Vec::new();
        if let Some(disp_json) = run_cmd("system_profiler", &["SPDisplaysDataType", "-json"]) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&disp_json) {
                if let Some(arr) = val["SPDisplaysDataType"].as_array() {
                    for g in arr {
                        let name = g["sppci_model"]
                            .as_str()
                            .or_else(|| g["_name"].as_str())
                            .unwrap_or("Apple GPU")
                            .to_string();
                        let cores = g["sppci_cores"].as_str().unwrap_or("");
                        let full_name = if !cores.is_empty() {
                            format!("{} ({}-core GPU)", name, cores)
                        } else {
                            name.clone()
                        };
                        let vram = g["spdisplays_vram"]
                            .as_str()
                            .or_else(|| g["spdisplays_vram_shared"].as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| format!("{:.0} GB Unified", ram_gb));
                        let vendor = classify_vendor(&full_name);
                        gpus.push(GpuInfo {
                            name: full_name,
                            vram_label: vram,
                            vendor,
                        });
                    }
                }
            }
        }
        if gpus.is_empty() {
            gpus.push(GpuInfo {
                name: "Apple Integrated GPU".to_string(),
                vram_label: format!("{:.0} GB Unified", ram_gb),
                vendor: GpuVendor::Apple,
            });
        }

        return (os_name, cpu_name, cpu_ghz, ram_gb, ram_mhz, ram_type, gpus);
    }

    #[cfg(target_os = "windows")]
    {
        let os_name = "Windows x64".to_string();
        let cpu_json = run_cmd(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "Get-CimInstance Win32_Processor | Select-Object -First 1 Name,MaxClockSpeed | ConvertTo-Json",
            ],
        );
        let mut cpu_name = "x86_64 Processor".to_string();
        let mut cpu_ghz = None;
        if let Some(txt) = cpu_json {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                if let Some(n) = v["Name"].as_str() {
                    cpu_name = n.trim().to_string();
                }
                if let Some(mhz) = v["MaxClockSpeed"].as_f64() {
                    if mhz > 0.0 {
                        cpu_ghz = Some(mhz / 1000.0);
                    }
                }
            }
        }

        let ram_gb = run_cmd(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory",
            ],
        )
        .and_then(|s| s.parse::<f64>().ok())
        .map(|b| b / (1024.0 * 1024.0 * 1024.0))
        .unwrap_or(8.0);

        let ram_mhz = run_cmd(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "(Get-CimInstance Win32_PhysicalMemory | Select-Object -First 1).ConfiguredClockSpeed",
            ],
        )
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|&m| m > 0);

        let mut gpus = Vec::new();
        if let Some(gpu_txt) = run_cmd(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "Get-CimInstance Win32_VideoController | Select-Object Name,AdapterRAM | ConvertTo-Json",
            ],
        ) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&gpu_txt) {
                let items: Vec<&serde_json::Value> = if let Some(arr) = val.as_array() {
                    arr.iter().collect()
                } else {
                    vec![&val]
                };
                for item in items {
                    if let Some(name) = item["Name"].as_str() {
                        let vram_bytes = item["AdapterRAM"].as_f64().unwrap_or(0.0);
                        let vram_label = if vram_bytes > 0.0 {
                            format!("{:.1} GB VRAM", vram_bytes / (1024.0 * 1024.0 * 1024.0))
                        } else {
                            "Shared / System VRAM".to_string()
                        };
                        gpus.push(GpuInfo {
                            name: name.trim().to_string(),
                            vram_label,
                            vendor: classify_vendor(name),
                        });
                    }
                }
            }
        }

        return (
            os_name,
            cpu_name,
            cpu_ghz,
            ram_gb,
            ram_mhz,
            "DDR Memory".to_string(),
            gpus,
        );
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let os_name = "Linux".to_string();
        let mut cpu_name = "Linux CPU".to_string();
        let mut cpu_ghz = None;
        if let Ok(cpuinfo) = std::fs::read_to_string("/proc/cpuinfo") {
            for line in cpuinfo.lines() {
                if line.starts_with("model name") && cpu_name == "Linux CPU" {
                    if let Some((_, val)) = line.split_once(':') {
                        cpu_name = val.trim().to_string();
                    }
                } else if line.starts_with("cpu MHz") && cpu_ghz.is_none() {
                    if let Some((_, val)) = line.split_once(':') {
                        if let Ok(mhz) = val.trim().parse::<f64>() {
                            cpu_ghz = Some(mhz / 1000.0);
                        }
                    }
                }
            }
        }
        if let Ok(khz_str) =
            std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq")
        {
            if let Ok(khz) = khz_str.trim().parse::<f64>() {
                cpu_ghz = Some(khz / 1_000_000.0);
            }
        }

        let mut ram_gb = 8.0;
        if let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo") {
            for line in meminfo.lines() {
                if line.starts_with("MemTotal:") {
                    let kb_str: String = line.chars().filter(|c| c.is_ascii_digit()).collect();
                    if let Ok(kb) = kb_str.parse::<f64>() {
                        ram_gb = kb / (1024.0 * 1024.0);
                    }
                    break;
                }
            }
        }

        let mut gpus = Vec::new();
        if let Some(nvsmi) = run_cmd(
            "nvidia-smi",
            &[
                "--query-gpu=name,memory.total",
                "--format=csv,noheader,nounits",
            ],
        ) {
            for line in nvsmi.lines() {
                if let Some((name, mb)) = line.split_once(',') {
                    let vram_gb = mb.trim().parse::<f64>().unwrap_or(0.0) / 1024.0;
                    gpus.push(GpuInfo {
                        name: name.trim().to_string(),
                        vram_label: format!("{:.1} GB VRAM", vram_gb),
                        vendor: GpuVendor::Nvidia,
                    });
                }
            }
        }
        if gpus.is_empty() {
            if let Some(lspci) = run_cmd("lspci", &[]) {
                for line in lspci.lines() {
                    if line.contains("VGA compatible controller")
                        || line.contains("3D controller")
                        || line.contains("Display controller")
                    {
                        let name = line
                            .split(':')
                            .nth(2)
                            .unwrap_or(line)
                            .trim()
                            .to_string();
                        let vendor = classify_vendor(&name);
                        gpus.push(GpuInfo {
                            name,
                            vram_label: "System / Dedicated VRAM".to_string(),
                            vendor,
                        });
                    }
                }
            }
        }

        (
            os_name,
            cpu_name,
            cpu_ghz,
            ram_gb,
            None,
            "System RAM".to_string(),
            gpus,
        )
    }
}

fn estimate_apple_silicon_ghz(cpu_name: &str) -> Option<f64> {
    if cpu_name.contains("M4") {
        Some(4.4)
    } else if cpu_name.contains("M3") {
        Some(4.05)
    } else if cpu_name.contains("M2") {
        Some(3.5)
    } else if cpu_name.contains("M1") {
        Some(3.2)
    } else {
        None
    }
}

fn classify_vendor(name: &str) -> GpuVendor {
    let lower = name.to_lowercase();
    if lower.contains("apple") {
        GpuVendor::Apple
    } else if lower.contains("nvidia") || lower.contains("geforce") || lower.contains("rtx") || lower.contains("quadro") {
        GpuVendor::Nvidia
    } else if lower.contains("amd") || lower.contains("radeon") {
        GpuVendor::Amd
    } else if lower.contains("intel") || lower.contains("arc") || lower.contains("uhd") || lower.contains("iris") {
        GpuVendor::Intel
    } else {
        GpuVendor::Other
    }
}

fn detect_ffmpeg_encoders(gpus: &[GpuInfo]) -> Vec<HardwareEncoderInfo> {
    let mut result = Vec::new();
    let ffmpeg = find_binary("ffmpeg");
    let out = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .output();

    let Ok(output) = out else {
        return result;
    };
    if !output.status.success() {
        return result;
    }
    let text = String::from_utf8_lossy(&output.stdout);

    let has_apple = gpus.iter().any(|g| g.vendor == GpuVendor::Apple) || cfg!(target_os = "macos");
    let has_nvidia = gpus.iter().any(|g| g.vendor == GpuVendor::Nvidia);
    let has_amd = gpus.iter().any(|g| g.vendor == GpuVendor::Amd);
    let has_intel = gpus.iter().any(|g| g.vendor == GpuVendor::Intel);

    let checks: &[(&str, &str, &str, &str, bool, bool)] = &[
        ("h264_videotoolbox", "Apple VideoToolbox H.264", "Apple GPU", "MP4 / MOV (Fast 4K)", true, has_apple),
        ("hevc_videotoolbox", "Apple VideoToolbox HEVC", "Apple GPU", "MP4 / 10-bit 4K", true, has_apple),
        ("prores_videotoolbox", "Apple VideoToolbox ProRes", "Apple Media Engine", "ProRes 422 / HQ / 4444", true, has_apple),
        ("h264_nvenc", "NVIDIA NVENC H.264", "NVIDIA GPU", "MP4 / Fast Hardware", true, has_nvidia),
        ("hevc_nvenc", "NVIDIA NVENC HEVC", "NVIDIA GPU", "MP4 / 10-bit 4K", true, has_nvidia),
        ("h264_amf", "AMD AMF H.264", "AMD Radeon GPU", "MP4 / Fast Hardware", true, has_amd),
        ("hevc_amf", "AMD AMF HEVC", "AMD Radeon GPU", "MP4 / 4K Hardware", true, has_amd),
        ("h264_qsv", "Intel QuickSync H.264", "Intel GPU", "MP4 / Fast Hardware", true, has_intel),
        ("hevc_qsv", "Intel QuickSync HEVC", "Intel GPU", "MP4 / 4K Hardware", true, has_intel),
        ("h264_vaapi", "Linux VA-API H.264", "Linux GPU", "MP4 Hardware", true, cfg!(target_os = "linux")),
        ("libx264", "x264 Software", "CPU Fallback", "MP4 (Universal)", false, true),
        ("libx265", "x265 Software", "CPU Fallback", "HEVC MP4 (High Compression)", false, true),
        ("prores_ks", "ProRes KS Software", "CPU Mastering", "ProRes 422 / 422 HQ / 4444", false, true),
    ];

    for &(codec, name, kind, formats, is_gpu, hw_match) in checks {
        if hw_match && text.contains(codec) {
            result.push(HardwareEncoderInfo {
                name: name.to_string(),
                ffmpeg_codec: codec.to_string(),
                kind_label: kind.to_string(),
                supported_formats: formats.to_string(),
                is_gpu,
            });
        }
    }

    result
}

fn detect_disk_free_gb() -> f64 {
    #[cfg(target_os = "windows")]
    {
        if let Some(txt) = run_cmd(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "(Get-PSDrive -Name C).Free",
            ],
        ) {
            if let Ok(bytes) = txt.trim().parse::<f64>() {
                return bytes / (1024.0 * 1024.0 * 1024.0);
            }
        }
        return 0.0;
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(out) = run_cmd("df", &["-k", "."]) {
            if let Some(line) = out.lines().nth(1) {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() >= 4 {
                    if let Ok(kb) = cols[3].parse::<f64>() {
                        return kb / (1024.0 * 1024.0);
                    }
                }
            }
        }
        0.0
    }
}

fn sample_cpu_pct(cpu_cores: usize) -> f32 {
    #[cfg(target_os = "windows")]
    {
        if let Some(txt) = run_cmd(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "(Get-CimInstance Win32_Processor | Measure-Object -Property LoadPercentage -Average).Average",
            ],
        ) {
            if let Ok(v) = txt.trim().parse::<f32>() {
                return v.clamp(0.0, 100.0);
            }
        }
        return 0.0;
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(out) = run_cmd("ps", &["-A", "-o", "%cpu"]) {
            let sum: f32 = out
                .lines()
                .skip(1)
                .filter_map(|l| l.trim().parse::<f32>().ok())
                .sum();
            return (sum / (cpu_cores.max(1) as f32)).clamp(0.0, 100.0);
        }
        0.0
    }
}

fn sample_ram_used_gb(total_ram_gb: f64) -> f64 {
    #[cfg(target_os = "macos")]
    {
        if let Some(out) = run_cmd("vm_stat", &[]) {
            let mut page_size: f64 = if cfg!(target_arch = "aarch64") { 16384.0 } else { 4096.0 };
            let mut pages_used: f64 = 0.0;
            for line in out.lines() {
                if line.contains("page size of") {
                    let digits: String = line.chars().filter(|c| c.is_ascii_digit()).collect();
                    if let Ok(ps) = digits.parse::<f64>() {
                        if ps > 0.0 {
                            page_size = ps;
                        }
                    }
                } else if line.starts_with("Pages active:")
                    || line.starts_with("Pages wired down:")
                    || line.starts_with("Pages occupied by compressor:")
                {
                    let digits: String = line.chars().filter(|c| c.is_ascii_digit()).collect();
                    if let Ok(p) = digits.parse::<f64>() {
                        pages_used += p;
                    }
                }
            }
            let gb = (pages_used * page_size) / (1024.0 * 1024.0 * 1024.0);
            return gb.clamp(0.1, total_ram_gb);
        }
        total_ram_gb * 0.45
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(txt) = run_cmd(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "(Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory",
            ],
        ) {
            if let Ok(free_kb) = txt.trim().parse::<f64>() {
                let free_gb = free_kb / (1024.0 * 1024.0);
                return (total_ram_gb - free_gb).clamp(0.1, total_ram_gb);
            }
        }
        total_ram_gb * 0.45
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        if let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo") {
            let mut avail_kb = None;
            for line in meminfo.lines() {
                if line.starts_with("MemAvailable:") {
                    let kb_str: String = line.chars().filter(|c| c.is_ascii_digit()).collect();
                    avail_kb = kb_str.parse::<f64>().ok();
                    break;
                }
            }
            if let Some(akb) = avail_kb {
                return (total_ram_gb - (akb / (1024.0 * 1024.0))).clamp(0.1, total_ram_gb);
            }
        }
        total_ram_gb * 0.45
    }
}

fn run_cmd(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin).args(args).output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        None
    }
}
