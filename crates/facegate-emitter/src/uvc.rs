//! Thin, safe wrapper over the `uvcvideo` `UVCIOC_CTRL_QUERY` ioctl
//! (`linux/uvcvideo.h`).

use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;

/// UVC request codes (UVC 1.5 spec, table A-8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Query {
    SetCur = 0x01,
    GetCur = 0x81,
    GetMin = 0x82,
    GetMax = 0x83,
    GetRes = 0x84,
    GetLen = 0x85,
    GetInfo = 0x86,
    GetDef = 0x87,
}

/// `struct uvc_xu_control_query` from `linux/uvcvideo.h`.
#[repr(C)]
#[derive(Debug)]
#[allow(dead_code, reason = "fields are read by the kernel, not by Rust code")]
struct UvcXuControlQuery {
    unit: u8,
    selector: u8,
    query: u8,
    size: u16,
    data: *mut u8,
}

/// Linux `_IOWR(type, nr, size)`.
const fn iowr(ty: u8, nr: u8, size: usize) -> u64 {
    const READ: u64 = 2;
    const WRITE: u64 = 1;
    ((READ | WRITE) << 30) | ((size as u64) << 16) | ((ty as u64) << 8) | nr as u64
}

/// `UVCIOC_CTRL_QUERY = _IOWR('u', 0x21, struct uvc_xu_control_query)`.
pub const UVCIOC_CTRL_QUERY: u64 = iowr(b'u', 0x21, std::mem::size_of::<UvcXuControlQuery>());

/// Run one XU query. `data` must be exactly as long as the control (see [`get_len`]).
pub fn query(dev: &File, unit: u8, selector: u8, q: Query, data: &mut [u8]) -> io::Result<()> {
    let size = u16::try_from(data.len()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut arg = UvcXuControlQuery { unit, selector, query: q as u8, size, data: data.as_mut_ptr() };
    // SAFETY: `arg` is a correctly laid out `uvc_xu_control_query` whose `data`
    // points to `size` writable bytes that outlive the call; the fd is open.
    let rc = unsafe { libc::ioctl(dev.as_raw_fd(), UVCIOC_CTRL_QUERY as _, &mut arg) };
    if rc < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// Length in bytes of an XU control.
pub fn get_len(dev: &File, unit: u8, selector: u8) -> io::Result<u16> {
    let mut buf = [0u8; 2];
    query(dev, unit, selector, Query::GetLen, &mut buf)?;
    Ok(u16::from_le_bytes(buf))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    fn ioctl_number_matches_kernel_header() {
        // Value of UVCIOC_CTRL_QUERY on 64-bit Linux.
        assert_eq!(std::mem::size_of::<UvcXuControlQuery>(), 16);
        assert_eq!(UVCIOC_CTRL_QUERY, 0xC010_7521);
    }
}
