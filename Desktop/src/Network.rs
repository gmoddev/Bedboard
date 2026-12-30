pub struct Response {
    pub Status: u32,
    #[cfg(any(test, not(feature = "hosted")))]
    pub Remaining: Option<u32>,
    #[cfg(any(test, not(feature = "hosted")))]
    pub Reset: Option<u32>,
    pub Retry: Option<u32>,
    pub Body: Vec<u8>,
}

#[cfg(all(not(feature = "development-api"), any(test, not(feature = "hosted"))))]
pub fn Lookup(_: &str, _: &crate::Vault::Key, _: &qck_native_app::Work::JobToken) -> Result<Response, ()> {
    Err(())
}

#[cfg(feature = "development-api")]
pub use Tls::Lookup;

#[cfg(feature = "hosted")]
pub use Tls::Send;

#[cfg(any(feature = "development-api", feature = "hosted"))]
mod Tls {
    use super::Response;
    use crate::Vault::Wipe;
    #[cfg(feature = "development-api")]
    use crate::{Protocol::PublicId, Vault::Key};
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

    #[cfg(feature = "development-api")]
    pub fn Lookup(Id: &str, Secret: &Key, Cancel: &JobToken) -> Result<Response, ()> {
        if !PublicId(Id) || !Cancel.Current() {
            return Err(());
        }
        Send(
            "api.hypixel.net",
            "GET",
            &format!("/v2/player?uuid={Id}"),
            Secret.Header(),
            &[],
            4 * 1024 * 1024,
            Cancel,
        )
    }

    struct PrivateHeaders(Vec<u16>);
    impl Drop for PrivateHeaders {
        fn drop(&mut self) {
            Wipe(&mut self.0);
        }
    }

    // Both modes have one fixed origin. Never follow a redirect or log headers.
    pub fn Send(
        Host: &str,
        Method: &str,
        Path: &str,
        Headers: Vec<u16>,
        Body: &[u8],
        Limit: usize,
        Cancel: &JobToken,
    ) -> Result<Response, ()> {
        let Headers = PrivateHeaders(Headers);
        if !Cancel.Current() || Headers.0.last() != Some(&0) {
            return Err(());
        }
        let (Port, Security, Proxy) = (443, WINHTTP_FLAG_SECURE, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY);
        #[cfg(all(test, feature = "hosted"))]
        let (Host, Port, Security, Proxy) = match std::env::var("BEDBOARD_TEST_PORT") {
            Ok(V) if Host == "stats.example.invalid" => (
                "127.0.0.1",
                V.parse::<u16>().map_err(|_| ())?,
                0,
                WINHTTP_ACCESS_TYPE_NO_PROXY,
            ),
            _ => (Host, Port, Security, Proxy),
        };
        let Deadline = Instant::now() + Duration::from_secs(12);
        unsafe {
            let Session = Http::New(WinHttpOpen(
                Wide(concat!("Bedboard/", env!("CARGO_PKG_VERSION"), " (Windows)")).as_ptr(),
                Proxy,
                null(),
                null(),
                0,
            ))?;
            if WinHttpSetTimeouts(Session.0, 2200, 3000, 3000, 4500) == 0 {
                return Err(());
            }
            let Peer = Http::New(WinHttpConnect(Session.0, Wide(Host).as_ptr(), Port, 0))?;
            let Path = Wide(Path);
            let Request = Http::New(WinHttpOpenRequest(
                Peer.0,
                Wide(Method).as_ptr(),
                Path.as_ptr(),
                null(),
                null(),
                null(),
                Security | WINHTTP_FLAG_REFRESH,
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
            let Size = Body.len() as u32;
            let Source = if Body.is_empty() { null() } else { Body.as_ptr().cast() };
            let Sent = WinHttpSendRequest(
                Request.0,
                Headers.0.as_ptr(),
                (Headers.0.len() - 1) as u32,
                Source,
                Size,
                Size,
                0,
            );
            drop(Headers);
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
                #[cfg(any(test, not(feature = "hosted")))]
                Remaining: Request.Seconds("RateLimit-Remaining"),
                #[cfg(any(test, not(feature = "hosted")))]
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
                if Reply.Body.len() + Count as usize > Limit {
                    return Err(());
                }
                Reply.Body.extend_from_slice(&Buffer[..Count as usize]);
            }
        }
    }
}
