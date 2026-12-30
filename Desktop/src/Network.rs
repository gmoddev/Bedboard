pub struct Response {
    pub Status: u32,
    pub Remaining: Option<u32>,
    pub Reset: Option<u32>,
    pub Retry: Option<u32>,
    pub Body: Vec<u8>,
}

#[cfg(not(feature = "development-api"))]
pub fn Lookup(_: &str, _: &crate::Vault::Key, _: &qck_native_app::Work::JobToken) -> Result<Response, ()> {
    Err(())
}

#[cfg(feature = "development-api")]
pub use Developer::Lookup;

#[cfg(feature = "development-api")]
mod Developer {
    use super::Response;
    // The only outbound request. Never follow redirects with the private header,
    // send the key to the mod, or include a URL, header or response in diagnostics.
    use crate::{
        Protocol::PublicId,
        Vault::{Key, Wipe},
    };
    use qck_native_app::{Windows::Wide, Work::JobToken};
    use std::{
        ptr::{null, null_mut},
        time::{Duration, Instant},
    };
    use windows_sys::Win32::Networking::WinHttp::*;

    struct Http(*mut std::ffi::c_void);
    impl Http {
        fn New(P: *mut std::ffi::c_void) -> Result<Self, ()> {
            if P.is_null() {
                Err(())
            } else {
                Ok(Self(P))
            }
        }
        fn Seconds(&self, Name: &str) -> Option<u32> {
            let mut Buffer = [0u16; 32];
            let mut Size = std::mem::size_of_val(&Buffer) as u32;
            if unsafe {
                WinHttpQueryHeaders(
                    self.0,
                    WINHTTP_QUERY_CUSTOM,
                    Wide(Name).as_ptr(),
                    Buffer.as_mut_ptr().cast(),
                    &mut Size,
                    null_mut(),
                )
            } == 0
            {
                return None;
            }
            String::from_utf16(&Buffer[..Buffer.iter().position(|C| *C == 0)?])
                .ok()?
                .trim()
                .parse()
                .ok()
        }
    }
    impl Drop for Http {
        fn drop(&mut self) {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }

    pub fn Lookup(Id: &str, Secret: &Key, Cancel: &JobToken) -> Result<Response, ()> {
        if !PublicId(Id) || !Cancel.Current() {
            return Err(());
        }
        let Deadline = Instant::now() + Duration::from_secs(12);
        unsafe {
            let Session = Http::New(WinHttpOpen(
                Wide(concat!("Bedboard/", env!("CARGO_PKG_VERSION"), " (Windows)")).as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ))?;
            if WinHttpSetTimeouts(Session.0, 2200, 3000, 3000, 4500) == 0 {
                return Err(());
            }
            let Peer = Http::New(WinHttpConnect(Session.0, Wide("api.hypixel.net").as_ptr(), 443, 0))?;
            let Path = Wide(&format!("/v2/player?uuid={Id}"));
            let Request = Http::New(WinHttpOpenRequest(
                Peer.0,
                Wide("GET").as_ptr(),
                Path.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE | WINHTTP_FLAG_REFRESH,
            ))?;
            let Disabled = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
            if WinHttpSetOption(
                Request.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&Disabled as *const u32).cast(),
                4,
            ) == 0
                || !Cancel.Current()
                || Instant::now() > Deadline
            {
                return Err(());
            }
            let mut Headers = Secret.Header();
            let Sent = WinHttpSendRequest(Request.0, Headers.as_ptr(), (Headers.len() - 1) as u32, null(), 0, 0, 0);
            Wipe(&mut Headers);
            if Sent == 0 || WinHttpReceiveResponse(Request.0, null_mut()) == 0 || !Cancel.Current() {
                return Err(());
            }
            let mut Status = 0u32;
            let mut Size = 4;
            if WinHttpQueryHeaders(
                Request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut Status as *mut u32).cast(),
                &mut Size,
                null_mut(),
            ) == 0
            {
                return Err(());
            }
            let mut Reply = Response {
                Status,
                Remaining: Request.Seconds("RateLimit-Remaining"),
                Reset: Request.Seconds("RateLimit-Reset"),
                Retry: Request.Seconds("Retry-After"),
                Body: Vec::new(),
            };
            if Status != 200 {
                return Ok(Reply);
            }
            let mut Buffer = [0u8; 16384];
            loop {
                if !Cancel.Current() || Instant::now() > Deadline {
                    return Err(());
                }
                let mut Count = 0;
                if WinHttpReadData(Request.0, Buffer.as_mut_ptr().cast(), Buffer.len() as u32, &mut Count) == 0 {
                    return Err(());
                }
                if Count == 0 {
                    return Ok(Reply);
                }
                if Reply.Body.len() + Count as usize > 4 * 1024 * 1024 {
                    return Err(());
                }
                Reply.Body.extend_from_slice(&Buffer[..Count as usize]);
            }
        }
    }
}
