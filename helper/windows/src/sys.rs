//! Small Windows calls the measuring needs.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_BUFFER_OVERFLOW};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
    IP_ADAPTER_ADDRESSES_LH,
};
use windows_sys::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::addr::Locals;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// The full path of a running program.
pub fn process_path(pid: u32) -> Option<String> {
    match pid {
        // Neither has a program file that can be asked for.
        0 => return Some("Idle".into()),
        4 => return Some("System".into()),
        _ => {}
    }
    // SAFETY: the handle is checked and closed; the buffer's length is passed.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buffer = vec![0u16; 32768];
        let mut len = buffer.len() as u32;
        let ok =
            QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        (ok != 0).then(|| String::from_utf16_lossy(&buffer[..len as usize]))
    }
}

/// The addresses of every network adapter.
pub fn locals() -> Locals {
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 16 * 1024u32;
    let mut found = Vec::new();
    for _ in 0..3 {
        // u64 keeps the buffer aligned for the structures written into it.
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let first = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: the buffer is at least `size` bytes, and the lists walked
        // below point into it while it is alive.
        unsafe {
            let status = GetAdaptersAddresses(
                u32::from(AF_UNSPEC),
                flags,
                std::ptr::null(),
                first,
                &mut size,
            );
            if status == ERROR_BUFFER_OVERFLOW {
                continue;
            }
            if status != 0 {
                break;
            }
            let mut adapter = first;
            while !adapter.is_null() {
                let mut unicast = (*adapter).FirstUnicastAddress;
                while !unicast.is_null() {
                    let sockaddr = (*unicast).Address.lpSockaddr;
                    let prefix = (*unicast).OnLinkPrefixLength;
                    if !sockaddr.is_null() {
                        let family = (*sockaddr).sa_family;
                        if family == AF_INET {
                            let v4 = &*sockaddr.cast::<SOCKADDR_IN>();
                            let bytes = v4.sin_addr.S_un.S_addr.to_ne_bytes();
                            found.push((IpAddr::V4(Ipv4Addr::from(bytes)), prefix));
                        } else if family == AF_INET6 {
                            let v6 = &*sockaddr.cast::<SOCKADDR_IN6>();
                            let bytes = v6.sin6_addr.u.Byte;
                            found.push((IpAddr::V6(Ipv6Addr::from(bytes)), prefix));
                        }
                    }
                    unicast = (*unicast).Next;
                }
                adapter = (*adapter).Next;
            }
        }
        break;
    }
    Locals::new(found)
}
