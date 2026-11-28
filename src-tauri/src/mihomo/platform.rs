/// 按运行环境而非用户输入选包。仅选择明确标注指令集的桌面二进制。
pub(super) fn candidates(os: &str, arch: &str, level: u8, tag: &str) -> Vec<String> {
    let (platform, ext, legacy): (&str, &str, &[&str]) = match os {
        "windows" => ("windows", "zip", &["go125", "go120"]),
        "macos" => ("darwin", "gz", &["go124", "go122", "go120"]),
        "linux" => ("linux", "gz", &["go123", "go120"]),
        _ => return vec![],
    };
    let (variants, baseline) = match arch {
        "x86_64" => (
            (1..=level.clamp(1, 3))
                .rev()
                .map(|n| format!("amd64-v{n}"))
                .collect(),
            "amd64-v1",
        ),
        "aarch64" => (vec!["arm64".to_owned()], "arm64"),
        "x86" if os != "macos" => (vec!["386".to_owned()], "386"),
        _ => return vec![],
    };
    variants
        .into_iter()
        .chain(legacy.iter().map(|go| format!("{baseline}-{go}")))
        .map(|v| format!("mihomo-{platform}-{v}-{tag}.{ext}"))
        .collect()
}

#[cfg(target_arch = "x86_64")]
pub(super) fn cpu_level() -> u8 {
    use std::arch::x86_64::__cpuid;
    // LAHF/SAHF 在 64 位模式下是 Go v2 的独立要求；SSE4.2 不能替代这项检查。
    let lahf = unsafe { __cpuid(0x80000000).eax >= 0x80000001 && __cpuid(0x80000001).ecx & 1 != 0 };
    if !(lahf
        && is_x86_feature_detected!("cmpxchg16b")
        && is_x86_feature_detected!("popcnt")
        && is_x86_feature_detected!("sse3")
        && is_x86_feature_detected!("ssse3")
        && is_x86_feature_detected!("sse4.1")
        && is_x86_feature_detected!("sse4.2"))
    {
        return 1;
    }
    if is_x86_feature_detected!("avx")
        && is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("bmi1")
        && is_x86_feature_detected!("bmi2")
        && is_x86_feature_detected!("f16c")
        && is_x86_feature_detected!("fma")
        && is_x86_feature_detected!("lzcnt")
        && is_x86_feature_detected!("movbe")
    {
        3
    } else {
        2
    }
}
#[cfg(not(target_arch = "x86_64"))]
pub(super) fn cpu_level() -> u8 {
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn x64_never_upgrades_past_host() {
        let names = candidates("windows", "x86_64", 2, "v1.19.34");
        assert_eq!(names[0], "mihomo-windows-amd64-v2-v1.19.34.zip");
        assert_eq!(names[1], "mihomo-windows-amd64-v1-v1.19.34.zip");
        assert!(names.iter().all(|name| !name.contains("-v3-")));
        assert!(names.last().unwrap().contains("v1-go120-"));
    }
    #[test]
    fn arm_and_32_bit_stay_on_architecture() {
        assert_eq!(
            candidates("macos", "aarch64", 3, "v1")[0],
            "mihomo-darwin-arm64-v1.gz"
        );
        assert_eq!(
            candidates("linux", "x86", 3, "v1")[0],
            "mihomo-linux-386-v1.gz"
        );
        assert!(candidates("linux", "powerpc", 3, "v1").is_empty());
        assert!(candidates("android", "x86_64", 3, "v1").is_empty());
    }
}
