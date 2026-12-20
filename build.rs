use std::{env, fs, path::PathBuf, process::Command};

// The bundled GNU linker takes a COFF object, not an MSVC .res file.
// Write a single .rsrc section with a type -> icon ID -> language tree.
fn directory(buf: &mut Vec<u8>, count: usize) -> usize {
    let pos = buf.len();
    buf.extend([0; 14]);
    buf.extend((count as u16).to_le_bytes());
    buf.resize(buf.len() + 8 * count, 0);
    pos
}

fn item(buf: &mut [u8], parent: usize, n: usize, id: u32, at: usize, folder: bool) {
    let i = parent + 16 + n * 8;
    buf[i..i + 4].copy_from_slice(&id.to_le_bytes());
    let value = at as u32 | if folder { 0x80000000 } else { 0 };
    buf[i + 4..i + 8].copy_from_slice(&value.to_le_bytes());
}

fn coff(groups: [Vec<Vec<u8>>; 2]) -> Vec<u8> {
    let mut section = Vec::new();
    let mut reloc = Vec::new();
    let root = directory(&mut section, 2);
    for (n, list) in groups.iter().enumerate() {
        let ids = directory(&mut section, list.len());
        item(&mut section, root, n, [3, 14][n], ids, true);
        for (i, image) in list.iter().enumerate() {
            let lang = directory(&mut section, 1);
            item(&mut section, ids, i, i as u32 + 1, lang, true);
            let entry = section.len();
            item(&mut section, lang, 0, 0, entry, false);
            // IMAGE_RESOURCE_DATA_ENTRY. Relocate the first word relative to the image base.
            section.extend((entry as u32 + 16).to_le_bytes());
            section.extend((image.len() as u32).to_le_bytes());
            section.extend([0; 8]);
            section.extend(image);
            while section.len() % 4 != 0 {
                section.push(0)
            }
            reloc.extend((entry as u32).to_le_bytes());
            reloc.extend(0u32.to_le_bytes());
            reloc.extend(3u16.to_le_bytes()); // IMAGE_REL_AMD64_ADDR32NB
        }
    }
    let raw = 60u32; // COFF header + one section header
    let fixups = raw + section.len() as u32;
    let mut obj = vec![0x64, 0x86, 1, 0, 0, 0, 0, 0];
    obj.extend((fixups + reloc.len() as u32).to_le_bytes());
    obj.extend(1u32.to_le_bytes());
    obj.extend([0; 4]);
    obj.extend(b".rsrc\0\0\0");
    obj.extend([0; 8]);
    obj.extend((section.len() as u32).to_le_bytes());
    obj.extend(raw.to_le_bytes());
    obj.extend(fixups.to_le_bytes());
    obj.extend([0; 4]);
    obj.extend(((reloc.len() / 10) as u16).to_le_bytes());
    obj.extend([0; 2]);
    obj.extend(0x40300040u32.to_le_bytes());
    assert_eq!(obj.len(), raw as usize);
    obj.extend(section);
    obj.extend(reloc);
    obj.extend(b".rsrc\0\0\0");
    obj.extend([0, 0, 0, 0, 1, 0, 0, 0, 3, 0]); // local symbol at section start
    obj.extend(4u32.to_le_bytes());
    obj
}
fn icons(dir: &std::path::Path) {
    let mut images = Vec::new();
    let mut groups = Vec::new();
    let mut index = 1u16;
    for file in ["mx2", "waiting", "warning"] {
        let path = format!("installer/{file}.ico");
        println!("cargo:rerun-if-changed={path}");
        let data = fs::read(path).unwrap();
        assert_eq!(&data[..4], &[0, 0, 1, 0]);
        let count = u16::from_le_bytes([data[4], data[5]]) as usize;
        let mut table = data[..6].to_vec();
        for entry in data[6..6 + count * 16].chunks_exact(16) {
            let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
            let at = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
            images.push(data[at..at + size].to_vec());
            table.extend(&entry[..12]);
            table.extend(index.to_le_bytes());
            index += 1;
        }
        groups.push(table);
    }
    let path = dir.join("mx2.o");
    fs::write(&path, coff([images, groups])).unwrap();
    println!("cargo:rustc-link-arg-bin=mx2-bridge={}", path.display());
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        icons(&PathBuf::from(env::var_os("OUT_DIR").unwrap()));
    }
    if env::var("TARGET").unwrap() != "x86_64-pc-windows-gnu" {
        return;
    }
    // The Rust GNU self-contained distribution only includes selected import libraries.
    let output = Command::new(env::var_os("RUSTC").unwrap())
        .args(["--print", "sysroot"])
        .output()
        .unwrap();
    let lld = PathBuf::from(String::from_utf8(output.stdout).unwrap().trim())
        .join("lib/rustlib")
        .join(env::var("HOST").unwrap())
        .join("bin/rust-lld.exe");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rustc-link-search=native={}", dir.display());
    for (name,exports) in [("hid","HidD_GetHidGuid HidD_GetAttributes HidD_GetPreparsedData HidD_FreePreparsedData HidP_GetCaps HidD_GetInputReport"),("cfgmgr32","CM_Get_Device_Interface_List_SizeW CM_Get_Device_Interface_ListW")] {
        fs::write(dir.join(format!("{name}.def")),format!("LIBRARY {name}.dll\nEXPORTS\n{}\n",exports.replace(' ',"\n"))).unwrap();
        let status=Command::new(&lld).current_dir(&dir).args(["-flavor","link","/lib","/machine:x64"])
                 .arg(format!("/def:{name}.def")).arg(format!("/out:lib{name}.a")).status().unwrap();
        assert!(status.success());
    }
}
