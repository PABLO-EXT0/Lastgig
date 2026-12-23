//! One end of a Windows named pipe that never waits.

use std::io::{self, Read, Write};

use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_BROKEN_PIPE, ERROR_NO_DATA, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE,
    },
    Storage::FileSystem::{
        CreateFileW, ReadFile, WriteFile, FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA, OPEN_EXISTING,
        SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
    },
    System::Pipes::{
        GetNamedPipeServerSessionId, SetNamedPipeHandleState, PIPE_NOWAIT, PIPE_READMODE_BYTE,
    },
};

/// Owns the handle.
pub struct Pipe(HANDLE);

// SAFETY: a file handle may be used from any thread.
unsafe impl Send for Pipe {}

impl Pipe {
    /// Takes over an open pipe handle that is in no-wait mode.
    ///
    /// # Safety
    /// `handle` must be a valid pipe handle that nothing else closes.
    pub unsafe fn from_handle(handle: HANDLE) -> Self {
        Self(handle)
    }

    pub fn handle(&self) -> HANDLE {
        self.0
    }

    /// Opens the helper's pipe, and makes sure a service made it.
    pub fn connect(name: &str) -> io::Result<Self> {
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: the name is terminated; the handle is checked and owned.
        unsafe {
            // Not GENERIC_WRITE: that includes the right to create more pipes
            // of this name, which the helper does not give away. The helper may
            // learn who we are but not act as us.
            let handle = CreateFileW(
                name.as_ptr(),
                GENERIC_READ | FILE_WRITE_DATA | FILE_WRITE_ATTRIBUTES,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                std::ptr::null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            let pipe = Self(handle);
            // Services run in session 0, where people's programs cannot.
            let mut session = u32::MAX;
            if GetNamedPipeServerSessionId(handle, &mut session) == 0 || session != 0 {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "the helper's pipe was not made by a service",
                ));
            }
            let mode = PIPE_READMODE_BYTE | PIPE_NOWAIT;
            if SetNamedPipeHandleState(handle, &mode, std::ptr::null(), std::ptr::null()) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(pipe)
        }
    }
}

impl Read for Pipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut n = 0;
        let len = buf.len().min(u32::MAX as usize) as u32;
        // SAFETY: the buffer and its length, on a handle we own.
        let ok = unsafe { ReadFile(self.0, buf.as_mut_ptr(), len, &mut n, std::ptr::null_mut()) };
        if ok != 0 {
            return Ok(n as usize);
        }
        let e = io::Error::last_os_error();
        match e.raw_os_error().map(|c| c as u32) {
            Some(ERROR_NO_DATA) => Err(io::ErrorKind::WouldBlock.into()),
            Some(ERROR_BROKEN_PIPE) => Ok(0),
            _ => Err(e),
        }
    }
}

impl Write for Pipe {
    /// Returns 0 while the other end has no room.
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut n = 0;
        // Small pieces: in no-wait mode a piece that does not fit is not
        // written at all.
        let len = buf.len().min(4096) as u32;
        // SAFETY: the buffer and its length, on a handle we own.
        let ok = unsafe { WriteFile(self.0, buf.as_ptr(), len, &mut n, std::ptr::null_mut()) };
        if ok != 0 {
            Ok(n as usize)
        } else {
            Err(io::Error::last_os_error())
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        // SAFETY: we own the handle.
        unsafe { CloseHandle(self.0) };
    }
}
