use super::EXE;
use anyhow::{bail, ensure, Context, Result};
use std::{
    fs,
    io::{self, Cursor, Read},
    path::Path,
    process::Stdio,
    time::Duration,
};

pub(super) fn unpack(bytes: &[u8], archive: &str, to: &Path) -> Result<()> {
    let mut out = fs::File::create_new(to)?;
    let write = |r: &mut dyn Read, f: &mut fs::File| -> Result<()> {
        const MAX_BINARY: u64 = 160 << 20;
        let len = io::copy(&mut r.take(MAX_BINARY + 1), f)?;
        ensure!(len > 0 && len <= MAX_BINARY, "invalid Mihomo binary size");
        Ok(())
    };
    if archive.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
        let mut found = false;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let name = entry.name();
            if !name.to_ascii_lowercase().ends_with(".exe") {
                continue;
            }
            ensure!(
                !found
                    && !name.contains('/')
                    && !name.as_bytes().contains(&92)
                    && (name == "mihomo.exe" || name.starts_with("mihomo-")),
                "unexpected executable in Mihomo ZIP"
            );
            write(&mut entry, &mut out)?;
            found = true;
        }
        ensure!(found, "Mihomo ZIP contains no binary");
    } else {
        write(&mut flate2::read::GzDecoder::new(bytes), &mut out)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        out.set_permissions(fs::Permissions::from_mode(0o700))?;
    }
    out.sync_all()?;
    Ok(())
}

pub(super) async fn compatible(stage: &Path, tag: &str) -> Result<bool> {
    let mut cmd = tokio::process::Command::new(stage.join(EXE));
    cmd.arg("-v")
        .current_dir(stage)
        .kill_on_drop(true)
        .stdin(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let output = match tokio::time::timeout(Duration::from_secs(8), cmd.output())
        .await
        .context("Mihomo version check timed out")?
    {
        Ok(out) => out,
        Err(e) => {
            #[cfg(windows)]
            if matches!(e.raw_os_error(), Some(193 | 216 | 1150 | 127)) {
                return Ok(false);
            }
            #[cfg(unix)]
            if e.raw_os_error() == Some(libc::ENOEXEC) {
                return Ok(false);
            }
            return Err(e).context("could not run the verified Mihomo binary");
        }
    };
    if !output.status.success() {
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            if output.status.signal() == Some(libc::SIGILL) {
                return Ok(false);
            }
        }
        #[cfg(windows)]
        if matches!(
            output.status.code().map(|n| n as u32),
            Some(0xc000001d | 0xc0000135 | 0xc0000139)
        ) {
            return Ok(false);
        }
        let diagnostic = String::from_utf8_lossy(&output.stderr);
        if diagnostic.contains("can only be run on AMD64 processors")
            || diagnostic.contains("requires macOS")
        {
            return Ok(false);
        }
        bail!(
            "verified Mihomo binary failed its version check ({})",
            output.status
        );
    }
    let text = String::from_utf8_lossy(&output.stdout);
    ensure!(
        text.split_whitespace()
            .any(|v| v.eq_ignore_ascii_case("mihomo"))
            && text.split_whitespace().any(|v| v == tag),
        "Mihomo version did not match the selected release"
    );
    Ok(true)
}
