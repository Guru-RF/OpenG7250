// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The kernel's arrival time of a datagram (SO_TIMESTAMP, read with recvmsg), for tests that
//! judge the spacing of packets as the receiving side saw them. A receive thread's own clock
//! stamps a packet when the thread runs, which bunches packets behind a busy scheduler; the
//! kernel's stamp is taken when the datagram arrives.
//!
//! Declared here for macOS and Linux, the systems the tests run on. Elsewhere `recv` gives no
//! stamp, and a test judges what it can without one.

use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::time::Duration;

/// Turn the kernel's arrival stamps on for `sock`. False where they are not available.
pub fn enable(sock: &UdpSocket) -> bool {
    imp::enable(sock)
}

/// Receive one datagram: its length, its sender, and the kernel's arrival time (since 1970) if
/// the socket has stamps on.
pub fn recv(sock: &UdpSocket, buf: &mut [u8]) -> io::Result<(usize, SocketAddr, Option<Duration>)> {
    imp::recv(sock, buf)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod imp {
    use std::ffi::{c_int, c_void};
    use std::io;
    use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
    use std::os::fd::AsRawFd;
    use std::time::Duration;

    #[cfg(target_os = "macos")]
    mod sys {
        pub const SOL_SOCKET: i32 = 0xffff;
        pub const SO_TIMESTAMP: i32 = 0x0400;
        pub const SCM_TIMESTAMP: i32 = 0x02;
        pub type IovLen = i32;
        pub type CtlLen = u32;
        pub type CmsgLen = u32;
        /// struct timeval: tv_sec (time_t, 64 bits), tv_usec (suseconds_t, 32 bits).
        #[repr(C)]
        pub struct TimeVal {
            pub sec: i64,
            pub usec: i32,
        }
    }

    #[cfg(target_os = "linux")]
    mod sys {
        pub const SOL_SOCKET: i32 = 1;
        pub const SO_TIMESTAMP: i32 = 29;
        pub const SCM_TIMESTAMP: i32 = 29;
        pub type IovLen = usize;
        pub type CtlLen = usize;
        pub type CmsgLen = usize;
        #[repr(C)]
        pub struct TimeVal {
            pub sec: i64,
            pub usec: i64,
        }
    }

    #[repr(C)]
    struct IoVec {
        base: *mut c_void,
        len: usize,
    }

    #[repr(C)]
    struct MsgHdr {
        name: *mut c_void,
        namelen: u32,
        iov: *mut IoVec,
        iovlen: sys::IovLen,
        control: *mut c_void,
        controllen: sys::CtlLen,
        flags: c_int,
    }

    #[repr(C)]
    struct CmsgHdr {
        len: sys::CmsgLen,
        level: c_int,
        kind: c_int,
    }

    unsafe extern "C" {
        fn setsockopt(fd: c_int, level: c_int, name: c_int, value: *const c_void, len: u32) -> c_int;
        fn recvmsg(fd: c_int, msg: *mut MsgHdr, flags: c_int) -> isize;
    }

    pub fn enable(sock: &UdpSocket) -> bool {
        let on: c_int = 1;
        // SAFETY: a valid socket descriptor and a c_int option value of its size.
        unsafe { setsockopt(sock.as_raw_fd(), sys::SOL_SOCKET, sys::SO_TIMESTAMP, (&on as *const c_int).cast(), size_of::<c_int>() as u32) == 0 }
    }

    /// The sender of an IPv4 datagram from its sockaddr_in. On macOS a sockaddr starts with its
    /// length and a one-byte family; on Linux the family is a u16 in host order. AF_INET is 2.
    fn sender(name: &[u8; 128]) -> Option<SocketAddr> {
        let inet = if cfg!(target_os = "macos") { name[1] == 2 } else { u16::from_ne_bytes([name[0], name[1]]) == 2 };
        inet.then(|| SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(name[4], name[5], name[6], name[7]), u16::from_be_bytes([name[2], name[3]]))))
    }

    pub fn recv(sock: &UdpSocket, buf: &mut [u8]) -> io::Result<(usize, SocketAddr, Option<Duration>)> {
        let mut name = [0u8; 128];
        // Room for one control message holding a timeval, 8-byte aligned.
        let mut control = [0u64; 8];
        let mut iov = IoVec { base: buf.as_mut_ptr().cast(), len: buf.len() };
        let mut msg = MsgHdr {
            name: name.as_mut_ptr().cast(),
            namelen: name.len() as u32,
            iov: &mut iov,
            iovlen: 1,
            control: control.as_mut_ptr().cast(),
            controllen: size_of_val(&control) as sys::CtlLen,
            flags: 0,
        };
        // SAFETY: every pointer in `msg` points into a live buffer of the length given, for the
        // duration of the call.
        let n = unsafe { recvmsg(sock.as_raw_fd(), &mut msg, 0) };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        let from = sender(&name).ok_or_else(|| io::Error::other("not an IPv4 sender"))?;
        // The first control message, if it is the timestamp. The data follows the header,
        // aligned to the header's own alignment (4 on macOS, 8 on Linux), which the header's
        // size already is.
        let mut stamp = None;
        if (msg.controllen as usize) >= size_of::<CmsgHdr>() + size_of::<sys::TimeVal>() {
            // SAFETY: the kernel wrote at least one header and a timeval into `control`, which
            // is 8-byte aligned and 64 bytes long.
            let h = unsafe { &*(control.as_ptr() as *const CmsgHdr) };
            if h.level == sys::SOL_SOCKET && h.kind == sys::SCM_TIMESTAMP {
                // On macOS the timeval starts at byte 12, not 8-byte aligned: read it unaligned.
                // SAFETY: inside `control`, as above.
                let tv = unsafe { std::ptr::read_unaligned((control.as_ptr() as *const u8).add(size_of::<CmsgHdr>()) as *const sys::TimeVal) };
                stamp = Some(Duration::from_secs(tv.sec as u64) + Duration::from_micros(tv.usec as u64));
            }
        }
        Ok((n as usize, from, stamp))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod imp {
    use std::io;
    use std::net::{SocketAddr, UdpSocket};
    use std::time::Duration;

    pub fn enable(_: &UdpSocket) -> bool {
        false
    }

    pub fn recv(sock: &UdpSocket, buf: &mut [u8]) -> io::Result<(usize, SocketAddr, Option<Duration>)> {
        sock.recv_from(buf).map(|(n, f)| (n, f, None))
    }
}
