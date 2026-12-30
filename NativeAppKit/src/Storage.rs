use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};
static NEXT: AtomicU64 = AtomicU64::new(0);
static LOG_LOCK: Mutex<()> = Mutex::new(());
static WRITE_LOCK: Mutex<()> = Mutex::new(());
struct StagedFile(PathBuf);
impl Drop for StagedFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub fn ReadBounded(Path: &Path, Limit: usize) -> Result<Option<Vec<u8>>, String> {
    let File = match fs::File::open(Path) {
        Ok(F) => F,
        Err(E) if E.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(E) => return Err(E.to_string()),
    };
    let mut Bytes = Vec::new();
    File.take(Limit.saturating_add(1) as u64)
        .read_to_end(&mut Bytes)
        .map_err(|E| E.to_string())?;
    if Bytes.len() > Limit {
        return Err("File exceeded its size limit.".into());
    }
    Ok(Some(Bytes))
}
/// Same-directory replacement with a unique create-new staging file. Atomic visibility,
/// not a multi-file transaction or a guarantee against every power-loss scenario.
pub fn AtomicWrite(Path: &Path, Bytes: &[u8]) -> Result<(), String> {
    let _Guard = WRITE_LOCK.lock().unwrap_or_else(|P| P.into_inner());
    let Parent = Path
        .parent()
        .filter(|P| !P.as_os_str().is_empty())
        .ok_or("An explicit destination directory is required.")?;
    fs::create_dir_all(Parent).map_err(|E| E.to_string())?;
    let mut Name = Path.file_name().ok_or("Missing file name.")?.to_os_string();
    Name.push(format!(
        ".{}.{}.pending",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let Pending = StagedFile(Parent.join(Name));
    let mut File = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&Pending.0)
        .map_err(|E| E.to_string())?;
    File.write_all(Bytes)
        .and_then(|_| File.sync_all())
        .map_err(|E| E.to_string())?;
    drop(File);
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let Wide = |P: &Path| P.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<_>>();
        if unsafe {
            windows_sys::Win32::Storage::FileSystem::MoveFileExW(
                Wide(&Pending.0).as_ptr(),
                Wide(Path).as_ptr(),
                1 | 8,
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
    }
    #[cfg(not(windows))]
    fs::rename(&Pending.0, Path).map_err(|E| E.to_string())?;
    Ok(())
}
pub fn Log(Directory: &Path, App: &str, Subsystem: &str, Message: &str) -> Result<(), String> {
    let _Guard = LOG_LOCK.lock().unwrap_or_else(|P| P.into_inner());
    fs::create_dir_all(Directory).map_err(|E| E.to_string())?;
    let Path = Directory.join("Diagnostics.log");
    if fs::metadata(&Path).is_ok_and(|M| M.len() > 1024 * 1024) {
        let Previous = Directory.join("Diagnostics.previous.log");
        if Previous.exists() {
            fs::remove_file(&Previous).map_err(|E| E.to_string())?;
        }
        fs::rename(&Path, &Previous).map_err(|E| E.to_string())?;
    }
    let Clean = |S: &str| S.chars().filter(|C| !C.is_control()).take(4096).collect::<String>();
    let Stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut File = OpenOptions::new()
        .append(true)
        .create(true)
        .open(Path)
        .map_err(|E| E.to_string())?;
    writeln!(File, "{Stamp} [{}:{}] {}", Clean(App), Clean(Subsystem), Clean(Message)).map_err(|E| E.to_string())
}
#[cfg(test)]
mod Tests {
    use super::*;
    #[test]
    fn ConcurrentAtomicWritesNeverMixPayloadsOrLeaveStagingFiles() {
        let Root = std::env::temp_dir().join(format!(
            "Qck-Storage-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let Path = Root.join("Preferences.ini");
        let Jobs = (0..8)
            .map(|I| {
                let P = Path.clone();
                std::thread::spawn(move || AtomicWrite(&P, &vec![I; 4096]).unwrap())
            })
            .collect::<Vec<_>>();
        for J in Jobs {
            J.join().unwrap();
        }
        let Bytes = ReadBounded(&Path, 4096).unwrap().unwrap();
        assert_eq!(Bytes.len(), 4096);
        assert!(Bytes.iter().all(|B| *B == Bytes[0]));
        assert!(ReadBounded(&Path, 4095).is_err());
        assert_eq!(fs::read_dir(&Root).unwrap().count(), 1);
        fs::remove_dir_all(Root).unwrap();
    }
}
