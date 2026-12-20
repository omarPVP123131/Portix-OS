use crate::syscall;

// Submódulos separados de este fichero (T-267); se reexportan enteros.
mod extra;
pub use extra::*;

pub const O_RDONLY: u32 = 0;
pub const O_WRONLY: u32 = 1;
pub const O_RDWR:   u32 = 2;
pub const O_CREAT:  u32 = 64;
pub const O_TRUNC:  u32 = 512;
pub const O_APPEND: u32 = 1024;

#[repr(C)]
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stat {
    pub st_dev: u64,
    pub st_ino: u64,
    pub st_nlink: u64,
    pub st_mode: u32,
    pub st_uid: u32,
    pub st_gid: u32,
    pub __pad0: u32,
    pub st_rdev: u64,
    pub st_size: i64,
    pub st_blksize: i64,
    pub st_blocks: i64,
    pub st_atime: i64,
    pub st_atime_nsec: i64,
    pub st_mtime: i64,
    pub st_mtime_nsec: i64,
    pub st_ctime: i64,
    pub st_ctime_nsec: i64,
    pub __unused: [i64; 3],
}

pub struct File {
    pub fd: i32,
}

impl File {
    pub fn open(path: &str, flags: u32) -> Result<Self, i64> {
        let mut buf = [0u8; 256];
        let bytes = path.as_bytes();
        let len = bytes.len().min(255);
        buf[..len].copy_from_slice(&bytes[..len]);
        buf[len] = 0;

        let fd = syscall::sys_open(buf.as_ptr(), flags);
        if fd < 0 {
            Err(fd)
        } else {
            Ok(Self { fd: fd as i32 })
        }
    }

    pub fn read(&self, buf: &mut [u8]) -> Result<usize, i64> {
        let ret = syscall::sys_read(self.fd, buf.as_mut_ptr(), buf.len());
        if ret < 0 {
            Err(ret)
        } else {
            Ok(ret as usize)
        }
    }

    pub fn write(&self, buf: &[u8]) -> Result<usize, i64> {
        let ret = syscall::sys_write(self.fd, buf.as_ptr(), buf.len());
        if ret < 0 {
            Err(ret)
        } else {
            Ok(ret as usize)
        }
    }

    pub fn lseek(&self, offset: i64, whence: i32) -> i64 {
        syscall::sys_lseek(self.fd, offset, whence)
    }

    pub fn fstat(&self) -> Result<Stat, i64> {
        let mut st = Stat::default();
        let ret = syscall::sys_fstat(self.fd, &mut st as *mut Stat as *mut u8);
        if ret < 0 {
            Err(ret)
        } else {
            Ok(st)
        }
    }
}

impl Drop for File {
    fn drop(&mut self) {
        if self.fd >= 0 {
            syscall::sys_close(self.fd);
        }
    }
}

pub fn mkdir(path: &str, mode: u32) -> i64 {
    let mut buf = [0u8; 256];
    let bytes = path.as_bytes();
    let len = bytes.len().min(255);
    buf[..len].copy_from_slice(&bytes[..len]);
    buf[len] = 0;
    syscall::sys_mkdir(buf.as_ptr(), mode)
}

pub fn stat(path: &str) -> Result<Stat, i64> {
    let mut buf = [0u8; 256];
    let bytes = path.as_bytes();
    let len = bytes.len().min(255);
    buf[..len].copy_from_slice(&bytes[..len]);
    buf[len] = 0;

    let mut st = Stat::default();
    let ret = syscall::sys_stat(buf.as_ptr(), &mut st as *mut Stat as *mut u8);
    if ret < 0 {
        Err(ret)
    } else {
        Ok(st)
    }
}

pub fn fstat(fd: i32, st: &mut Stat) -> Result<(), i64> {
    let ret = syscall::sys_fstat(fd, st as *mut Stat as *mut u8);
    if ret < 0 {
        Err(ret)
    } else {
        Ok(())
    }
}

pub fn chdir(path: &str) -> i64 {
    let mut buf = [0u8; 256];
    let bytes = path.as_bytes();
    let len = bytes.len().min(255);
    buf[..len].copy_from_slice(&bytes[..len]);
    buf[len] = 0;
    syscall::sys_chdir(buf.as_ptr())
}

pub fn getcwd(buf: &mut [u8]) -> Result<usize, i64> {
    let ret = syscall::sys_getcwd(buf.as_mut_ptr(), buf.len());
    if ret < 0 {
        Err(ret)
    } else {
        // find null terminator
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Ok(len)
    }
}

pub fn pipe() -> Result<(i32, i32), i64> {
    let mut fds = [0i32; 2];
    let ret = syscall::sys_pipe(fds.as_mut_ptr());
    if ret < 0 {
        Err(ret)
    } else {
        Ok((fds[0], fds[1]))
    }
}

pub fn unlink(path: &str) -> i32 {
    let mut buf = [0u8; 256];
    let bytes = path.as_bytes();
    let len = bytes.len().min(255);
    buf[..len].copy_from_slice(&bytes[..len]);
    buf[len] = 0;
    syscall::sys_unlink(buf.as_ptr()) as i32
}

pub fn dup(oldfd: i32) -> Result<i32, i64> {
    let ret = syscall::sys_dup(oldfd);
    if ret < 0 {
        Err(ret)
    } else {
        Ok(ret as i32)
    }
}

pub const F_DUPFD: i32 = 0;
pub const F_GETFD: i32 = 1;
pub const F_SETFD: i32 = 2;
pub const F_GETFL: i32 = 3;
pub const F_SETFL: i32 = 4;
pub const FD_CLOEXEC: u32 = 1;

pub fn fcntl(fd: i32, cmd: i32, arg: usize) -> Result<i64, i64> {
    let ret = syscall::sys_fcntl(fd, cmd, arg);
    if ret < 0 {
        Err(ret)
    } else {
        Ok(ret)
    }
}

pub fn ftruncate(fd: i32, length: i64) -> Result<i64, i64> {
    let ret = syscall::sys_ftruncate(fd, length);
    if ret < 0 {
        Err(ret)
    } else {
        Ok(ret)
    }
}

pub fn truncate(path: &str, length: i64) -> Result<i64, i64> {
    let mut buf = [0u8; 256];
    let bytes = path.as_bytes();
    let len = bytes.len().min(255);
    buf[..len].copy_from_slice(&bytes[..len]);
    buf[len] = 0;
    let ret = syscall::sys_truncate(buf.as_ptr(), length);
    if ret < 0 {
        Err(ret)
    } else {
        Ok(ret)
    }
}

pub fn rmdir(path: &str) -> Result<i32, i32> {
    let mut buf = [0u8; 256];
    let bytes = path.as_bytes();
    let len = bytes.len().min(255);
    buf[..len].copy_from_slice(&bytes[..len]);
    buf[len] = 0;
    let ret = syscall::sys_rmdir(buf.as_ptr()) as i32;
    if ret < 0 {
        Err(ret)
    } else {
        Ok(ret)
    }
}

pub fn isatty(fd: i32) -> bool {
    let mut st = Stat::default();
    if fstat(fd, &mut st).is_ok() {
        (st.st_mode & 0o170000) == 0o020000 // S_IFCHR
    } else {
        false
    }
}

pub const F_OK: i32 = 0;
pub const X_OK: i32 = 1;
pub const W_OK: i32 = 2;
pub const R_OK: i32 = 4;

pub const O_CLOEXEC: i32 = 0x80000;
pub const O_NONBLOCK: i32 = 0x0800;

pub fn access(path: &str, mode: i32) -> Result<(), i64> {
    let mut buf = [0u8; 256];
    let bytes = path.as_bytes();
    let len = bytes.len().min(255);
    buf[..len].copy_from_slice(&bytes[..len]);
    buf[len] = 0;
    let ret = syscall::sys_access(buf.as_ptr(), mode);
    if ret == 0 {
        Ok(())
    } else {
        Err(ret)
    }
}

pub fn rename(oldpath: &str, newpath: &str) -> Result<(), i64> {
    let mut buf_old = [0u8; 256];
    let mut buf_new = [0u8; 256];
    let b_old = oldpath.as_bytes();
    let b_new = newpath.as_bytes();
    let l_old = b_old.len().min(255);
    let l_new = b_new.len().min(255);
    buf_old[..l_old].copy_from_slice(&b_old[..l_old]);
    buf_old[l_old] = 0;
    buf_new[..l_new].copy_from_slice(&b_new[..l_new]);
    buf_new[l_new] = 0;
    let ret = syscall::sys_rename(buf_old.as_ptr(), buf_new.as_ptr());
    if ret == 0 {
        Ok(())
    } else {
        Err(ret)
    }
}

pub fn pipe2(flags: i32) -> Result<(i32, i32), i64> {
    let mut fds = [0i32; 2];
    let ret = syscall::sys_pipe2(fds.as_mut_ptr(), flags);
    if ret == 0 {
        Ok((fds[0], fds[1]))
    } else {
        Err(ret)
    }
}

pub fn umask(mask: u32) -> u32 {
    syscall::sys_umask(mask)
}

pub fn statvfs(path: &str, st: &mut syscall::Statvfs) -> Result<(), i64> {
    let mut buf = [0u8; 256];
    let b = path.as_bytes();
    let l = b.len().min(255);
    buf[..l].copy_from_slice(&b[..l]);
    buf[l] = 0;
    let ret = syscall::sys_statvfs(buf.as_ptr(), st as *mut syscall::Statvfs);
    if ret == 0 {
        Ok(())
    } else {
        Err(ret as i64)
    }
}

pub fn symlink(target: &str, linkpath: &str) -> Result<(), i64> {
    let mut tbuf = [0u8; 256];
    let mut lbuf = [0u8; 256];
    let tb = target.as_bytes();
    let lb = linkpath.as_bytes();
    let tl = tb.len().min(255);
    let ll = lb.len().min(255);
    tbuf[..tl].copy_from_slice(&tb[..tl]);
    tbuf[tl] = 0;
    lbuf[..ll].copy_from_slice(&lb[..ll]);
    lbuf[ll] = 0;
    let ret = syscall::sys_symlink(tbuf.as_ptr(), lbuf.as_ptr());
    if ret == 0 {
        Ok(())
    } else {
        Err(ret as i64)
    }
}

pub fn readlink(path: &str, buf: &mut [u8]) -> Result<usize, i64> {
    let mut pbuf = [0u8; 256];
    let pb = path.as_bytes();
    let pl = pb.len().min(255);
    pbuf[..pl].copy_from_slice(&pb[..pl]);
    pbuf[pl] = 0;
    let ret = syscall::sys_readlink(pbuf.as_ptr(), buf.as_mut_ptr(), buf.len());
    if ret >= 0 {
        Ok(ret as usize)
    } else {
        Err(ret)
    }
}

pub fn lstat(path: &str, st: &mut Stat) -> Result<(), i64> {
    let mut pbuf = [0u8; 256];
    let pb = path.as_bytes();
    let pl = pb.len().min(255);
    pbuf[..pl].copy_from_slice(&pb[..pl]);
    pbuf[pl] = 0;
    let ret = syscall::sys_lstat(pbuf.as_ptr(), st as *mut Stat);
    if ret == 0 {
        Ok(())
    } else {
        Err(ret)
    }
}

pub fn fsync(fd: i32) -> Result<(), i64> {
    let ret = syscall::sys_fsync(fd);
    if ret == 0 {
        Ok(())
    } else {
        Err(ret)
    }
}

pub fn fdatasync(fd: i32) -> Result<(), i64> {
    let ret = syscall::sys_fdatasync(fd);
    if ret == 0 {
        Ok(())
    } else {
        Err(ret)
    }
}

pub fn chmod(path: &str, mode: u32) -> Result<(), i64> {
    let mut pbuf = [0u8; 256];
    let pb = path.as_bytes();
    let pl = pb.len().min(255);
    pbuf[..pl].copy_from_slice(&pb[..pl]);
    pbuf[pl] = 0;
    let ret = syscall::sys_chmod(pbuf.as_ptr(), mode);
    if ret == 0 {
        Ok(())
    } else {
        Err(ret)
    }
}

pub fn fchmod(fd: i32, mode: u32) -> Result<(), i64> {
    let ret = syscall::sys_fchmod(fd, mode);
    if ret == 0 {
        Ok(())
    } else {
        Err(ret)
    }
}

pub fn chown(path: &str, owner: u32, group: u32) -> Result<(), i64> {
    let mut pbuf = [0u8; 256];
    let pb = path.as_bytes();
    let pl = pb.len().min(255);
    pbuf[..pl].copy_from_slice(&pb[..pl]);
    pbuf[pl] = 0;
    let ret = syscall::sys_chown(pbuf.as_ptr(), owner, group);
    if ret == 0 {
        Ok(())
    } else {
        Err(ret)
    }
}

pub fn fchown(fd: i32, owner: u32, group: u32) -> Result<(), i64> {
    let ret = syscall::sys_fchown(fd, owner, group);
    if ret == 0 {
        Ok(())
    } else {
        Err(ret)
    }
}

pub fn link(oldpath: &str, newpath: &str) -> Result<(), i64> {
    let mut obuf = [0u8; 256];
    let ob = oldpath.as_bytes();
    let ol = ob.len().min(255);
    obuf[..ol].copy_from_slice(&ob[..ol]);
    obuf[ol] = 0;

    let mut nbuf = [0u8; 256];
    let nb = newpath.as_bytes();
    let nl = nb.len().min(255);
    nbuf[..nl].copy_from_slice(&nb[..nl]);
    nbuf[nl] = 0;

    let ret = syscall::sys_link(obuf.as_ptr(), nbuf.as_ptr());
    if ret == 0 {
        Ok(())
    } else {
        Err(ret)
    }
}

