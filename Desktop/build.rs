#![allow(non_snake_case)]
#[path = "src/Mark.rs"]
mod Mark;

fn Icon() -> Vec<u8> {
    let Sizes = [16u8, 32, 48, 64];
    let mut Out = vec![0, 0, 1, 0, Sizes.len() as u8, 0];
    let mut Pixels = vec![];
    for S in Sizes {
        let N = S as u32;
        let Start = Pixels.len();
        for V in [40u32, N, N * 2, 0x200001, 0, N * N * 4, 0, 0, 0, 0] {
            Pixels.extend(V.to_le_bytes());
        }
        for Y in (0..N).rev() {
            for X in 0..N {
                let Code = Mark::BED[(Y * 16 / N) as usize].as_bytes()[(X * 16 / N) as usize];
                let Color = if Code == b'.' {
                    0
                } else {
                    Mark::INK[(Code - b'0') as usize] | 0xff000000
                };
                Pixels.extend(Color.to_le_bytes());
            }
        }
        Pixels.resize(Pixels.len() + (N.div_ceil(32) * 4 * N) as usize, 0);
        Out.extend([S, S, 0, 0, 1, 0, 32, 0]);
        Out.extend(((Pixels.len() - Start) as u32).to_le_bytes());
        Out.extend(((6 + Sizes.len() * 16 + Start) as u32).to_le_bytes());
    }
    Out.extend(Pixels);
    Out
}

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Manifest =
        std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("resources/App.manifest");
    println!("cargo:rerun-if-changed=resources/App.manifest");
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", Manifest.display());
    println!("cargo:rerun-if-changed=src/Mark.rs");
    println!("cargo:rerun-if-env-changed=RC");
    let Out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(Out.join("Bedboard.ico"), Icon()).unwrap();
    let Version = env!("CARGO_PKG_VERSION");
    let WindowsVersion = Version.split('-').next().unwrap().replace('.', ",") + ",0";
    let Resource = format!(
        r#"101 ICON "Bedboard.ico"
1 VERSIONINFO
 FILEVERSION {WindowsVersion}
 PRODUCTVERSION {WindowsVersion}
 FILEOS 0x40004
 FILETYPE 0x1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904b0"
  BEGIN
   VALUE "FileDescription", "Bedboard - Bed Wars companion\0"
   VALUE "FileVersion", "{Version}\0"
   VALUE "InternalName", "Bedboard\0"
   VALUE "OriginalFilename", "Bedboard.exe\0"
   VALUE "ProductName", "Bedboard\0"
   VALUE "ProductVersion", "{Version}\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END
"#
    );
    std::fs::write(Out.join("Bedboard.rc"), Resource).unwrap();
    let Rc = std::env::var_os("RC").unwrap_or_else(|| "rc.exe".into());
    let Status = std::process::Command::new(Rc)
        .current_dir(&Out)
        .args(["/nologo", "/fo", "Bedboard.res", "Bedboard.rc"])
        .status()
        .unwrap();
    assert!(Status.success(), "Could not create the Windows app icon.");
    println!("cargo:rustc-link-arg={}", Out.join("Bedboard.res").display());
}
