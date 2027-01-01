use std::{
    ffi::c_void,
    io::{self, Read, Write},
    ptr,
    sync::atomic::AtomicBool,
};

use windows_sys::Win32::{Foundation::GetLastError, Networking::WinHttp::*};

use super::wide;
use crate::{
    Error, Fetch, Result,
    fetch::{USER_AGENT, copy},
};

const HTTPS: u16 = 443;
const CONNECT_LIMIT: i32 = 10_000;
const ANSWER_LIMIT: i32 = 20_000;

pub struct WinHttp;

impl Fetch for WinHttp {
    fn get(&self, url: &str, max: u64, out: &mut dyn Write, cancel: &AtomicBool) -> Result<()> {
        let (host, path) = url
            .strip_prefix("https://")
            .and_then(|rest| rest.split_once('/'))
            .ok_or_else(|| Error::Failed(format!("{url} is not an https address.")))?;
        let (host, path) = (wide(host), format!("/{path}"));
        copy(move || Body::open(&host, &path), max, out, cancel)
    }
}

struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self> {
        if handle.is_null() {
            Err(last_error())
        } else {
            Ok(Self(handle))
        }
    }

    fn set(&self, option: u32, value: u32) -> Result<()> {
        check(unsafe {
            WinHttpSetOption(
                self.0,
                option,
                (&raw const value).cast(),
                size_of::<u32>() as u32,
            )
        })
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn open_session() -> Result<Handle> {
    let agent = wide(USER_AGENT);
    let session = Handle::new(unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            ptr::null(),
            ptr::null(),
            0,
        )
    })?;
    check(unsafe {
        WinHttpSetTimeouts(
            session.0,
            CONNECT_LIMIT,
            CONNECT_LIMIT,
            ANSWER_LIMIT,
            ANSWER_LIMIT,
        )
    })?;
    let tls_1_2 = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2;
    let tls_1_3 = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
    session
        .set(WINHTTP_OPTION_SECURE_PROTOCOLS, tls_1_2 | tls_1_3)
        .or_else(|_| session.set(WINHTTP_OPTION_SECURE_PROTOCOLS, tls_1_2))?;
    session.set(
        WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP,
    )?;
    session.set(WINHTTP_OPTION_MAX_HTTP_AUTOMATIC_REDIRECTS, 5)?;
    Ok(session)
}

fn open_request(connection: &Handle, path: &str) -> Result<Handle> {
    let (verb, path) = (wide("GET"), wide(path));
    let request = Handle::new(unsafe {
        WinHttpOpenRequest(
            connection.0,
            verb.as_ptr(),
            path.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    })?;
    request.set(WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_DISABLE_COOKIES)?;
    Ok(request)
}

fn status(request: &Handle) -> Result<u32> {
    let mut code = 0u32;
    let mut size = size_of::<u32>() as u32;
    check(unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            (&raw mut code).cast(),
            &mut size,
            ptr::null_mut(),
        )
    })?;
    Ok(code)
}

struct Body {
    request: Handle,
    _connection: Handle,
    _session: Handle,
}

impl Body {
    fn open(host: &[u16], path: &str) -> Result<Self> {
        let session = open_session()?;
        let connection =
            Handle::new(unsafe { WinHttpConnect(session.0, host.as_ptr(), HTTPS, 0) })?;
        let request = open_request(&connection, path)?;
        check(unsafe { WinHttpSendRequest(request.0, ptr::null(), 0, ptr::null(), 0, 0, 0) })?;
        check(unsafe { WinHttpReceiveResponse(request.0, ptr::null_mut()) })?;
        match status(&request)? {
            200 => Ok(Self {
                request,
                _connection: connection,
                _session: session,
            }),
            code => Err(Error::Network(format!("it answered with an error, {code}"))),
        }
    }
}

impl Read for Body {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut read = 0;
        let wanted = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        let ok = unsafe {
            WinHttpReadData(
                self.request.0,
                buffer.as_mut_ptr().cast(),
                wanted,
                &mut read,
            )
        };
        if ok == 0 {
            return Err(io::Error::other(reason(unsafe { GetLastError() })));
        }
        Ok(read as usize)
    }
}

fn check(ok: i32) -> Result<()> {
    if ok == 0 { Err(last_error()) } else { Ok(()) }
}

fn last_error() -> Error {
    Error::Network(reason(unsafe { GetLastError() }))
}

fn reason(code: u32) -> String {
    match code {
        ERROR_WINHTTP_TIMEOUT => "it took too long to answer".into(),
        ERROR_WINHTTP_NAME_NOT_RESOLVED => "its address wasn't found".into(),
        ERROR_WINHTTP_CANNOT_CONNECT => "the connection was refused".into(),
        ERROR_WINHTTP_CONNECTION_ERROR => "the connection was lost".into(),
        ERROR_WINHTTP_SECURE_FAILURE => "the secure connection failed".into(),
        code => format!("Windows error {code}"),
    }
}
