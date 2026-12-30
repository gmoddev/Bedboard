#[cfg(any(test, not(feature = "hosted")))]
use qck_native_app::Storage;
#[cfg(any(test, not(feature = "hosted")))]
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};

pub fn Wipe<T: Default>(Data: &mut [T]) {
    for Part in Data {
        unsafe {
            std::ptr::write_volatile(Part, T::default());
        }
    }
}

// Intentionally neither Clone nor Debug. The service owns the sole long-lived copy.
pub struct Key(Vec<u8>);
impl Drop for Key {
    fn drop(&mut self) {
        Wipe(&mut self.0);
    }
}

impl Key {
    pub fn Read(mut Bytes: Vec<u8>) -> Option<Self> {
        let Trim = Bytes.trim_ascii();
        if !(24..=128).contains(&Trim.len())
            || !Trim.iter().all(|B| B.is_ascii_alphanumeric() || b"-_.".contains(B))
        {
            Wipe(&mut Bytes);
            return None;
        }
        let Copy = Trim.to_vec();
        Wipe(&mut Bytes);
        Some(Self(Copy))
    }

    #[cfg(any(feature = "development-api", test))]
    pub fn Header(&self) -> Vec<u16> {
        let mut Result = Vec::with_capacity(192);
        Result.extend("Accept: application/json\r\nAPI-Key: ".encode_utf16());
        Result.extend(self.0.iter().map(|C| *C as u16));
        Result.extend("\r\n\0".encode_utf16());
        Result
    }
}
#[cfg(any(test, not(feature = "hosted")))]
impl Key {
    pub fn Save(&self, Dir: &Path) -> Result<(), ()> {
        let Data = Protect(&self.0, true)?;
        Storage::AtomicWrite(&Dir.join("Key.dpapi"), &Data).map_err(|_| ())
    }

    pub fn Load(Dir: &Path) -> Result<Option<Self>, ()> {
        let Some(Data) = Storage::ReadBounded(&Dir.join("Key.dpapi"), 8192).map_err(|_| ())? else {
            return Ok(None);
        };
        Ok(Some(Self::Read(Protect(&Data, false)?).ok_or(())?))
    }

    pub fn Remove(Dir: &Path) -> Result<(), ()> {
        match std::fs::remove_file(Dir.join("Key.dpapi")) {
            Ok(()) => Ok(()),
            Err(E) if E.kind() == std::io::ErrorKind::NotFound => Ok(()),
            _ => Err(()),
        }
    }
}

pub fn Protect(Data: &[u8], Seal: bool) -> Result<Vec<u8>, ()> {
    if Data.is_empty() || Data.len() > 4 * 1024 * 1024 {
        return Err(());
    }
    let Input = CRYPT_INTEGER_BLOB {
        cbData: Data.len() as u32,
        pbData: Data.as_ptr().cast_mut(),
    };
    let mut Output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    unsafe {
        let Status = if Seal {
            CryptProtectData(
                &Input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut Output,
            )
        } else {
            CryptUnprotectData(
                &Input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut Output,
            )
        };
        if Status == 0 || Output.pbData.is_null() {
            return Err(());
        }
        let Buffer = std::slice::from_raw_parts_mut(Output.pbData, Output.cbData as usize);
        let Result = Buffer.to_vec();
        Wipe(Buffer);
        LocalFree(Output.pbData.cast());
        Ok(Result)
    }
}

#[cfg(test)]
mod Tests {
    use super::*;
    use std::fs;
    #[test]
    fn RejectLineBreaksAndEmptyValues() {
        for S in [
            "",
            "short",
            "never-use-this-value\r\nX-Test: 1",
            "example key with a lot of spaces",
            "☃☃☃☃☃☃☃☃☃☃",
        ] {
            assert!(Key::Read(S.as_bytes().to_vec()).is_none());
        }
        assert!(Key::Read(vec![b'a'; 129]).is_none());
    }
    #[test]
    fn SyntheticKeyProtectedOnDisk() {
        let Root = std::env::temp_dir().join(format!("Bedboard-DPAPI-{}", std::process::id()));
        let Dummy = [b'z'; 32];
        let K = Key::Read(Dummy.to_vec()).unwrap();
        K.Save(&Root).unwrap();
        let Blob = fs::read(Root.join("Key.dpapi")).unwrap();
        assert!(!Blob.windows(Dummy.len()).any(|X| X == Dummy));
        let Restored = Key::Load(&Root).unwrap().unwrap();
        assert!(K.Header() == Restored.Header());
        assert!(String::from_utf16(&K.Header()).unwrap().contains("\r\nAPI-Key: "));
        Key::Remove(&Root).unwrap();
        assert!(Key::Load(&Root).unwrap().is_none());
        fs::remove_dir(Root).unwrap();
    }
}
