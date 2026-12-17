//! The DLLs a Windows executable loads before it runs: its import table (delay-loaded DLLs are
//! apart and load at their first call). None may be one Windows 10 1809 and later do not all ship.

use anyhow::{Context, Result, bail, ensure};
use std::{fs, path::Path};

/// The Visual C++ runtime is installed apart from Windows, and N and KN editions have no Media
/// Foundation without the Media Feature Pack: a missing one stops the program before it starts.
fn unshipped(dll: &str) -> bool {
    let dll = dll.to_ascii_lowercase();
    ["vcruntime", "msvcp", "mf"]
        .iter()
        .any(|prefix| dll.starts_with(prefix))
}

fn read<const N: usize>(image: &[u8], at: usize) -> Result<[u8; N]> {
    image
        .get(at..at + N)
        .and_then(|bytes| bytes.try_into().ok())
        .context("truncated PE file")
}

fn u16_at(image: &[u8], at: usize) -> Result<usize> {
    Ok(u16::from_le_bytes(read(image, at)?).into())
}

fn u32_at(image: &[u8], at: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(read(image, at)?).try_into()?)
}

/// The DLL names in the import table of a PE32 or PE32+ image, in its order.
pub fn dlls(image: &[u8]) -> Result<Vec<String>> {
    ensure!(image.starts_with(b"MZ"), "not a PE file");
    let pe = u32_at(image, 0x3c)?;
    ensure!(read::<4>(image, pe)? == *b"PE\0\0", "not a PE file");
    let coff = pe + 4;
    let optional = coff + 20;
    let directories = match u16_at(image, optional)? {
        0x10b => optional + 96,
        0x20b => optional + 112,
        magic => bail!("unknown PE optional header {magic:#x}"),
    };
    let imports = u32_at(image, directories + 8)?;
    if imports == 0 {
        return Ok(Vec::new());
    }
    let sections = optional + u16_at(image, coff + 16)?;
    let count = u16_at(image, coff + 2)?;
    let offset = |rva: usize| -> Result<usize> {
        for header in (0..count).map(|index| sections + index * 40) {
            let start = u32_at(image, header + 12)?;
            let size = u32_at(image, header + 8)?.max(u32_at(image, header + 16)?);
            if (start..start + size).contains(&rva) {
                return Ok(rva - start + u32_at(image, header + 20)?);
            }
        }
        bail!("RVA {rva:#x} is in no section")
    };
    let mut names = Vec::new();
    let mut descriptor = offset(imports)?;
    loop {
        let name = u32_at(image, descriptor + 12)?;
        if name == 0 {
            return Ok(names);
        }
        let start = offset(name)?;
        let len = image[start..]
            .iter()
            .position(|&byte| byte == 0)
            .context("unterminated DLL name")?;
        names.push(String::from_utf8_lossy(&image[start..start + len]).into_owned());
        descriptor += 20;
    }
}

/// Fails when `path` imports a DLL some supported Windows lacks; prints what it imports otherwise.
pub fn check(path: &Path) -> Result<()> {
    let dlls = dlls(&fs::read(path)?).with_context(|| path.display().to_string())?;
    let missing: Vec<_> = dlls.iter().filter(|dll| unshipped(dll)).cloned().collect();
    ensure!(
        missing.is_empty(),
        "{} imports {}, which some supported Windows lacks: link the C runtime in and delay-load Media Foundation",
        path.display(),
        missing.join(", ")
    );
    println!("{}: imports {}", path.display(), dlls.join(", "));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PE32+ image with one section holding an import table of `names`.
    fn image(names: &[&str]) -> Vec<u8> {
        const SECTION_RVA: usize = 0x1000;
        const SECTION_FILE: usize = 0x200;
        let mut section = vec![0; 20 * (names.len() + 1)];
        for (index, name) in names.iter().enumerate() {
            let rva = SECTION_RVA + section.len();
            section[index * 20 + 12..index * 20 + 16]
                .copy_from_slice(&u32::try_from(rva).unwrap().to_le_bytes());
            section.extend(name.as_bytes());
            section.push(0);
        }
        let mut image = vec![0; SECTION_FILE];
        image[..2].copy_from_slice(b"MZ");
        image[0x3c] = 0x40;
        image[0x40..0x44].copy_from_slice(b"PE\0\0");
        let (coff, optional) = (0x44, 0x58);
        image[coff + 2] = 1;
        image[coff + 16] = 240;
        image[optional..optional + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        image[optional + 120..optional + 124]
            .copy_from_slice(&u32::try_from(SECTION_RVA).unwrap().to_le_bytes());
        let header = optional + 240;
        let size = u32::try_from(section.len()).unwrap().to_le_bytes();
        image[header + 8..header + 12].copy_from_slice(&size);
        image[header + 12..header + 16]
            .copy_from_slice(&u32::try_from(SECTION_RVA).unwrap().to_le_bytes());
        image[header + 16..header + 20].copy_from_slice(&size);
        image[header + 20..header + 24]
            .copy_from_slice(&u32::try_from(SECTION_FILE).unwrap().to_le_bytes());
        image.extend(section);
        image
    }

    #[test]
    fn reads_the_import_table() {
        let names = ["KERNEL32.dll", "api-ms-win-crt-heap-l1-1-0.dll", "d2d1.dll"];
        assert_eq!(dlls(&image(&names)).unwrap(), names);
        assert!(dlls(&image(&[])).unwrap().is_empty());
        assert!(dlls(b"MZ").is_err());
    }

    #[test]
    fn names_what_windows_does_not_ship() {
        for dll in [
            "VCRUNTIME140.dll",
            "vcruntime140_1.dll",
            "MSVCP140.dll",
            "mfplat.dll",
            "MFReadWrite.dll",
        ] {
            assert!(unshipped(dll), "{dll}");
        }
        for dll in [
            "KERNEL32.dll",
            "api-ms-win-crt-runtime-l1-1-0.dll",
            "ucrtbase.dll",
            "xaudio2_8.dll",
            "dcomp.dll",
        ] {
            assert!(!unshipped(dll), "{dll}");
        }
    }
}
