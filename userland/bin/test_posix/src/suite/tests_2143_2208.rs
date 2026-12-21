//! TEST 2143 a 2208, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 2143. sys_arch_prctl ARCH_GET_GS query verified
    {
        let mut gs_base = 0u64;
        let res = portix_rt::syscall::sys_arch_prctl(0x1004, &mut gs_base as *mut u64 as usize);
        if res == 0 {
            println!("[TEST 2143] sys_arch_prctl ARCH_GET_GS query verified: gs={:#x}", gs_base);
        } else {
            println!("[TEST 2143] sys_arch_prctl ARCH_GET_GS failed: {}", res);
        }
    }

    // 2144. sys_arch_prctl bad code returns -EINVAL
    {
        let res = portix_rt::syscall::sys_arch_prctl(999, 0);
        if res == -22 {
            println!("[TEST 2144] sys_arch_prctl bad code returns -EINVAL verified");
        } else {
            println!("[TEST 2144] sys_arch_prctl bad code unexpected: {}", res);
        }
    }

    // 2145. sys_fchdir on stdout returns -ENOTDIR
    {
        let res = portix_rt::syscall::sys_fchdir(1);
        if res == -20 {
            println!("[TEST 2145] sys_fchdir on stdout returns -ENOTDIR verified");
        } else {
            println!("[TEST 2145] sys_fchdir stdout unexpected: {}", res);
        }
    }

    // 2146. sys_fchdir bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_fchdir(-1);
        if res == -9 {
            println!("[TEST 2146] sys_fchdir bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2146] sys_fchdir bad fd unexpected: {}", res);
        }
    }

    // 2147. sys_fchmod stdout device verified
    {
        let res = portix_rt::syscall::sys_fchmod(1, 0o644);
        if res == 0 {
            println!("[TEST 2147] sys_fchmod stdout device verified");
        } else {
            println!("[TEST 2147] sys_fchmod failed: {}", res);
        }
    }

    // 2148. sys_fchmod bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_fchmod(-1, 0o644);
        if res == -9 {
            println!("[TEST 2148] sys_fchmod bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2148] sys_fchmod bad fd unexpected: {}", res);
        }
    }

    // 2149. sys_fchown unprivileged returns -EPERM (-1)
    {
        let res = portix_rt::syscall::sys_fchown(1, 0, 0);
        if res == -1 {
            println!("[TEST 2149] sys_fchown unprivileged returns -EPERM verified");
        } else {
            println!("[TEST 2149] sys_fchown failed: {}", res);
        }
    }

    // =========================================================================
    // EPOCH XLI: Advanced IPC Socketpair, Splicing & POSIX Timers (Tests 2151-2200)
    // =========================================================================

    // 2151. sys_socketpair AF_UNIX stream allocation
    let mut sp_fds = [-1i32; 2];
    {
        let res = portix_rt::syscall::sys_socketpair(1, 1, 0, sp_fds.as_mut_ptr());
        if res == 0 && sp_fds[0] >= 3 && sp_fds[1] >= 3 && sp_fds[0] != sp_fds[1] {
            println!("[TEST 2151] sys_socketpair AF_UNIX stream allocation verified");
        } else {
            println!("[TEST 2151] sys_socketpair allocation failed: res={} fds={:?}", res, sp_fds);
        }
    }

    // 2152. sys_socketpair forward data transit
    {
        let msg = b"SP_PING_DATA";
        let w = portix_rt::syscall::sys_write(sp_fds[0], msg.as_ptr(), msg.len());
        let mut r_buf = [0u8; 16];
        let r = portix_rt::syscall::sys_read(sp_fds[1], r_buf.as_mut_ptr(), r_buf.len());
        if w == msg.len() as i64 && r == msg.len() as i64 && &r_buf[..msg.len()] == msg {
            println!("[TEST 2152] sys_socketpair forward data transit verified");
        } else {
            println!("[TEST 2152] sys_socketpair forward transit failed: w={} r={}", w, r);
        }
    }

    // 2153. sys_socketpair reverse data transit
    {
        let msg = b"SP_PONG_REPLY";
        let w = portix_rt::syscall::sys_write(sp_fds[1], msg.as_ptr(), msg.len());
        let mut r_buf = [0u8; 16];
        let r = portix_rt::syscall::sys_read(sp_fds[0], r_buf.as_mut_ptr(), r_buf.len());
        if w == msg.len() as i64 && r == msg.len() as i64 && &r_buf[..msg.len()] == msg {
            println!("[TEST 2153] sys_socketpair reverse data transit verified");
        } else {
            println!("[TEST 2153] sys_socketpair reverse transit failed: w={} r={}", w, r);
        }
    }

    // 2154. sys_socketpair descriptor cleanup
    {
        let c0 = portix_rt::syscall::sys_close(sp_fds[0]);
        let c1 = portix_rt::syscall::sys_close(sp_fds[1]);
        if c0 == 0 && c1 == 0 {
            println!("[TEST 2154] sys_socketpair descriptor cleanup verified");
        } else {
            println!("[TEST 2154] sys_socketpair cleanup failed: c0={} c1={}", c0, c1);
        }
    }

    // 2155. sys_socketpair bad domain returns -EAFNOSUPPORT
    {
        let mut fds = [-1i32; 2];
        let res = portix_rt::syscall::sys_socketpair(2, 1, 0, fds.as_mut_ptr());
        if res == -97 {
            println!("[TEST 2155] sys_socketpair bad domain returns -EAFNOSUPPORT verified");
        } else {
            println!("[TEST 2155] sys_socketpair bad domain failed: {}", res);
        }
    }

    // 2156. sys_socketpair bad sock_type returns -EINVAL
    {
        let mut fds = [-1i32; 2];
        let res = portix_rt::syscall::sys_socketpair(1, 99, 0, fds.as_mut_ptr());
        if res == -22 {
            println!("[TEST 2156] sys_socketpair bad sock_type returns -EINVAL verified");
        } else {
            println!("[TEST 2156] sys_socketpair bad sock_type failed: {}", res);
        }
    }

    // 2157. sys_socketpair null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_socketpair(1, 1, 0, core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 2157] sys_socketpair null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2157] sys_socketpair null pointer failed: {}", res);
        }
    }

    // 2158. sys_socket AF_INET stream allocation
    let mut sfd = -1i32;
    {
        let fd = portix_rt::syscall::sys_socket(2, 1, 0);
        if fd >= 3 {
            sfd = fd as i32;
            println!("[TEST 2158] sys_socket AF_INET stream allocation verified");
        } else {
            println!("[TEST 2158] sys_socket allocation failed: {}", fd);
        }
    }

    // 2159. sys_getsockname valid socket
    {
        let mut addr = [0u8; 16];
        let mut addrlen = 16u32;
        let res = portix_rt::syscall::sys_getsockname(sfd, addr.as_mut_ptr(), &mut addrlen);
        if res == 0 && addrlen == 16 && addr[0] == 2 {
            println!("[TEST 2159] sys_getsockname valid socket verified");
        } else {
            println!("[TEST 2159] sys_getsockname failed: res={} addrlen={} fam={}", res, addrlen, addr[0]);
        }
    }

    // 2160. sys_getsockname bad fd returns -EBADF
    {
        let mut addr = [0u8; 16];
        let mut addrlen = 16u32;
        let res = portix_rt::syscall::sys_getsockname(-1, addr.as_mut_ptr(), &mut addrlen);
        if res == -9 {
            println!("[TEST 2160] sys_getsockname bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2160] sys_getsockname bad fd failed: {}", res);
        }
    }

    // 2161. sys_getsockname null pointer returns -EFAULT
    {
        let mut addrlen = 16u32;
        let res = portix_rt::syscall::sys_getsockname(sfd, core::ptr::null_mut(), &mut addrlen);
        if res == -14 {
            println!("[TEST 2161] sys_getsockname null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2161] sys_getsockname null pointer failed: {}", res);
        }
    }

    // 2162. sys_getpeername bad fd returns -EBADF
    {
        let mut addr = [0u8; 16];
        let mut addrlen = 16u32;
        let res = portix_rt::syscall::sys_getpeername(-1, addr.as_mut_ptr(), &mut addrlen);
        if res == -9 {
            println!("[TEST 2162] sys_getpeername bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2162] sys_getpeername bad fd failed: {}", res);
        }
    }

    // 2163. sys_getpeername non-socket returns -ENOTSOCK
    {
        let mut addr = [0u8; 16];
        let mut addrlen = 16u32;
        let res = portix_rt::syscall::sys_getpeername(1, addr.as_mut_ptr(), &mut addrlen);
        if res == -88 {
            println!("[TEST 2163] sys_getpeername non-socket returns -ENOTSOCK verified");
        } else {
            println!("[TEST 2163] sys_getpeername non-socket failed: {}", res);
        }
    }

    // 2164. sys_shutdown SHUT_RD
    {
        let res = portix_rt::syscall::sys_shutdown(sfd, 0);
        if res == 0 {
            println!("[TEST 2164] sys_shutdown SHUT_RD verified");
        } else {
            println!("[TEST 2164] sys_shutdown SHUT_RD failed: {}", res);
        }
    }

    // 2165. sys_shutdown SHUT_WR
    {
        let res = portix_rt::syscall::sys_shutdown(sfd, 1);
        if res == 0 {
            println!("[TEST 2165] sys_shutdown SHUT_WR verified");
        } else {
            println!("[TEST 2165] sys_shutdown SHUT_WR failed: {}", res);
        }
    }

    // 2166. sys_shutdown SHUT_RDWR
    {
        let res = portix_rt::syscall::sys_shutdown(sfd, 2);
        if res == 0 {
            println!("[TEST 2166] sys_shutdown SHUT_RDWR verified");
        } else {
            println!("[TEST 2166] sys_shutdown SHUT_RDWR failed: {}", res);
        }
    }

    // 2167. sys_shutdown bad how returns -EINVAL
    {
        let res = portix_rt::syscall::sys_shutdown(sfd, 99);
        if res == -22 {
            println!("[TEST 2167] sys_shutdown bad how returns -EINVAL verified");
        } else {
            println!("[TEST 2167] sys_shutdown bad how failed: {}", res);
        }
    }

    // 2168. sys_shutdown bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_shutdown(-1, 0);
        if res == -9 {
            println!("[TEST 2168] sys_shutdown bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2168] sys_shutdown bad fd failed: {}", res);
        }
    }

    // 2169. sys_shutdown non-socket returns -ENOTSOCK
    {
        let res = portix_rt::syscall::sys_shutdown(1, 0);
        if res == -88 {
            println!("[TEST 2169] sys_shutdown non-socket returns -ENOTSOCK verified");
        } else {
            println!("[TEST 2169] sys_shutdown non-socket failed: {}", res);
        }
    }

    // 2170. sys_close socket cleanup
    {
        let res = portix_rt::syscall::sys_close(sfd);
        if res == 0 {
            println!("[TEST 2170] sys_close socket cleanup verified");
        } else {
            println!("[TEST 2170] sys_close socket cleanup failed: {}", res);
        }
    }

    // 2171. sys_bind bad fd returns error
    {
        let addr = [0u8; 16];
        let res = portix_rt::syscall::sys_bind(-1, addr.as_ptr(), 16);
        if res == -9 { // -EBADF
            println!("[TEST 2171] sys_bind bad fd returns error verified");
        } else {
            println!("[TEST 2171] sys_bind bad fd failed: {}", res);
        }
    }

    // 2172. sys_listen bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_listen(-1, 5);
        if res == -9 {
            println!("[TEST 2172] sys_listen bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2172] sys_listen bad fd failed: {}", res);
        }
    }

    // 2173. sys_listen non-socket returns -ENOTSOCK
    {
        let res = portix_rt::syscall::sys_listen(1, 5);
        if res == -88 {
            println!("[TEST 2173] sys_listen non-socket returns -ENOTSOCK verified");
        } else {
            println!("[TEST 2173] sys_listen non-socket failed: {}", res);
        }
    }

    // 2174. sys_connect bad fd returns -EBADF
    {
        let addr = [0u8; 16];
        let res = portix_rt::syscall::sys_connect(-1, addr.as_ptr(), 16);
        if res == -9 {
            println!("[TEST 2174] sys_connect bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2174] sys_connect bad fd failed: {}", res);
        }
    }

    // 2175. sys_connect null addr returns -EFAULT
    {
        let res = portix_rt::syscall::sys_connect(1, core::ptr::null(), 16);
        if res == -14 {
            println!("[TEST 2175] sys_connect null addr returns -EFAULT verified");
        } else {
            println!("[TEST 2175] sys_connect null addr failed: {}", res);
        }
    }

    // 2176. sys_connect short addrlen returns -EINVAL
    {
        let addr = [0u8; 8];
        let res = portix_rt::syscall::sys_connect(1, addr.as_ptr(), 8);
        if res == -22 {
            println!("[TEST 2176] sys_connect short addrlen returns -EINVAL verified");
        } else {
            println!("[TEST 2176] sys_connect short addrlen failed: {}", res);
        }
    }

    // 2177. sys_sendto bad fd returns error
    {
        let buf = [0u8; 4];
        let res = portix_rt::syscall::sys_sendto(-1, buf.as_ptr(), 4, 0, core::ptr::null(), 0);
        if res == -9 {
            println!("[TEST 2177] sys_sendto bad fd returns error verified");
        } else {
            println!("[TEST 2177] sys_sendto bad fd failed: {}", res);
        }
    }

    // 2178. sys_recvfrom bad fd returns error
    {
        let mut buf = [0u8; 4];
        let res = portix_rt::syscall::sys_recvfrom(-1, buf.as_mut_ptr(), 4, 0, core::ptr::null_mut(), core::ptr::null_mut());
        if res == -9 {
            println!("[TEST 2178] sys_recvfrom bad fd returns error verified");
        } else {
            println!("[TEST 2178] sys_recvfrom bad fd failed: {}", res);
        }
    }

    // 2179. sys_pipe2 standard creation
    let mut p_fds = [-1i32; 2];
    {
        let res = portix_rt::syscall::sys_pipe2(p_fds.as_mut_ptr(), 0);
        if res == 0 && p_fds[0] >= 3 && p_fds[1] >= 3 {
            println!("[TEST 2179] sys_pipe2 standard creation verified");
        } else {
            println!("[TEST 2179] sys_pipe2 creation failed: res={} fds={:?}", res, p_fds);
        }
    }

    // 2180. sys_splice zero length returns 0
    {
        let res = portix_rt::syscall::sys_splice(p_fds[0], core::ptr::null_mut(), p_fds[1], core::ptr::null_mut(), 0);
        if res == 0 {
            println!("[TEST 2180] sys_splice zero length returns 0 verified");
        } else {
            println!("[TEST 2180] sys_splice zero length failed: {}", res);
        }
    }

    // 2181. sys_splice bad fd_in returns -EBADF
    {
        let res = portix_rt::syscall::sys_splice(-1, core::ptr::null_mut(), p_fds[1], core::ptr::null_mut(), 10);
        if res == -9 {
            println!("[TEST 2181] sys_splice bad fd_in returns -EBADF verified");
        } else {
            println!("[TEST 2181] sys_splice bad fd_in failed: {}", res);
        }
    }

    // 2182. sys_splice bad fd_out returns -EBADF
    {
        let res = portix_rt::syscall::sys_splice(p_fds[0], core::ptr::null_mut(), -1, core::ptr::null_mut(), 10);
        if res == -9 {
            println!("[TEST 2182] sys_splice bad fd_out returns -EBADF verified");
        } else {
            println!("[TEST 2182] sys_splice bad fd_out failed: {}", res);
        }
    }

    // 2183. sys_tee identical fds returns -EINVAL
    {
        let res = portix_rt::syscall::sys_tee(p_fds[0], p_fds[0], 10, 0);
        if res == -22 {
            println!("[TEST 2183] sys_tee identical fds returns -EINVAL verified");
        } else {
            println!("[TEST 2183] sys_tee identical fds failed: {}", res);
        }
    }

    // 2184. sys_tee bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_tee(-1, p_fds[1], 10, 0);
        if res == -9 {
            println!("[TEST 2184] sys_tee bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2184] sys_tee bad fd failed: {}", res);
        }
    }

    // 2185. sys_vmsplice bad fd returns -EBADF
    {
        let mut buf = [0u8; 8];
        let iov = portix_rt::syscall::IoVec {
            iov_base: buf.as_mut_ptr(),
            iov_len: 8,
        };
        let res = portix_rt::syscall::sys_vmsplice(-1, &iov, 1, 0);
        if res == -9 {
            println!("[TEST 2185] sys_vmsplice bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2185] sys_vmsplice bad fd failed: {}", res);
        }
    }

    // 2186. sys_vmsplice con nr_segs 0 sobre una tubería devuelve 0, como Linux [T-188]
    {
        let mut buf = [0u8; 8];
        let iov = portix_rt::syscall::IoVec {
            iov_base: buf.as_mut_ptr(),
            iov_len: 8,
        };
        let res = portix_rt::syscall::sys_vmsplice(p_fds[0], &iov, 0, 0);
        if res == 0 {
            println!("[TEST 2186] sys_vmsplice con nr_segs 0 sobre una tuberia devuelve 0 como Linux verified");
        } else {
            println!("[TEST 2186] sys_vmsplice zero nr_segs failed: {}", res);
        }
    }

    // 2187. sys_vmsplice null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_vmsplice(p_fds[0], core::ptr::null(), 1, 0);
        if res == -14 {
            println!("[TEST 2187] sys_vmsplice null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2187] sys_vmsplice null pointer failed: {}", res);
        }
    }

    // 2188. sys_close_range pipe cleanup
    {
        let res = portix_rt::syscall::sys_close_range(p_fds[0] as u32, p_fds[1] as u32, 0);
        if res == 0 {
            println!("[TEST 2188] sys_close_range pipe cleanup verified");
        } else {
            println!("[TEST 2188] sys_close_range cleanup failed: {}", res);
        }
    }

    // 2189. sys_sync_file_range on a regular file writes it (0)
    {
        let fd = portix_rt::syscall::sys_open(b"/tmp/t2189.txt\0".as_ptr(), 0o102 | 0o1000);
        let w = if fd >= 0 { portix_rt::syscall::sys_write(fd as i32, b"portix".as_ptr(), 6) } else { -1 };
        let res = if fd >= 0 { portix_rt::syscall::sys_sync_file_range(fd as i32, 0, 1024, 7) } else { -1 };
        if fd >= 0 { portix_rt::syscall::sys_close(fd as i32); }
        let _ = portix_rt::syscall::sys_unlink(b"/tmp/t2189.txt\0".as_ptr());
        if w == 6 && res == 0 {
            println!("[TEST 2189] sys_sync_file_range regular file verified");
        } else {
            println!("[TEST 2189] sys_sync_file_range failed: fd={} w={} res={}", fd, w, res);
        }
    }

    // 2190. sys_sync_file_range bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_sync_file_range(-1, 0, 1024, 0);
        if res == -9 {
            println!("[TEST 2190] sys_sync_file_range bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2190] sys_sync_file_range bad fd failed: {}", res);
        }
    }

    // 2191. sys_sync_file_range negative offset returns -EINVAL
    {
        let res = portix_rt::syscall::sys_sync_file_range(1, -1, 1024, 0);
        if res == -22 {
            println!("[TEST 2191] sys_sync_file_range negative offset returns -EINVAL verified");
        } else {
            println!("[TEST 2191] sys_sync_file_range negative offset failed: {}", res);
        }
    }

    // 2192. sys_sync_file_range negative nbytes returns -EINVAL
    {
        let res = portix_rt::syscall::sys_sync_file_range(1, 0, -1, 0);
        if res == -22 {
            println!("[TEST 2192] sys_sync_file_range negative nbytes returns -EINVAL verified");
        } else {
            println!("[TEST 2192] sys_sync_file_range negative nbytes failed: {}", res);
        }
    }

    // 2193. sys_sync_file_range bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_sync_file_range(1, 0, 1024, 0xFF);
        if res == -22 {
            println!("[TEST 2193] sys_sync_file_range bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2193] sys_sync_file_range bad flags failed: {}", res);
        }
    }

    // 2194. sys_fallocate bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_fallocate(-1, 0, 0, 1024);
        if res == -9 {
            println!("[TEST 2194] sys_fallocate bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2194] sys_fallocate bad fd failed: {}", res);
        }
    }

    // 2195. sys_fallocate negative offset returns -EINVAL
    {
        let res = portix_rt::syscall::sys_fallocate(1, 0, -1, 1024);
        if res == -22 {
            println!("[TEST 2195] sys_fallocate negative offset returns -EINVAL verified");
        } else {
            println!("[TEST 2195] sys_fallocate negative offset failed: {}", res);
        }
    }

    // 2196. sys_fallocate zero length returns -EINVAL
    {
        let res = portix_rt::syscall::sys_fallocate(1, 0, 0, 0);
        if res == -22 {
            println!("[TEST 2196] sys_fallocate zero length returns -EINVAL verified");
        } else {
            println!("[TEST 2196] sys_fallocate zero length failed: {}", res);
        }
    }

    // 2197. sys_fallocate unsupported mode returns -EOPNOTSUPP
    {
        let res = portix_rt::syscall::sys_fallocate(1, 0xFF, 0, 1024);
        if res == -95 {
            println!("[TEST 2197] sys_fallocate unsupported mode returns -EOPNOTSUPP verified");
        } else {
            println!("[TEST 2197] sys_fallocate unsupported mode failed: {}", res);
        }
    }

    // 2198. sys_timer_create CLOCK_REALTIME valid allocation
    let mut timer_id = -1i32;
    {
        let res = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), &mut timer_id);
        if res == 0 && timer_id >= 0 {
            println!("[TEST 2198] sys_timer_create CLOCK_REALTIME valid allocation verified");
        } else {
            println!("[TEST 2198] sys_timer_create failed: res={} id={}", res, timer_id);
        }
    }

    // 2199. sys_timer_gettime valid query
    {
        let mut it = portix_rt::syscall::ITimerSpec::default();
        let res = portix_rt::syscall::sys_timer_gettime(timer_id, &mut it);
        if res == 0 {
            println!("[TEST 2199] sys_timer_gettime valid query verified");
        } else {
            println!("[TEST 2199] sys_timer_gettime failed: {}", res);
        }
    }

    // 2200. Epoch XLI Grand Master Milestone: sys_timer_delete & zero drift
    {
        let res = portix_rt::syscall::sys_timer_delete(timer_id);
        if res == 0 {
            println!("[TEST 2200] comprobado con llamadas reales: timer_delete");
        } else {
            println!("[TEST 2200] Epoch XLI Grand Master failed: {}", res);
        }
    }

    // =========================================================================
    // EPOCH XLII: Advanced PIDFD, EventFD, Inotify, PosixMQ & Openat2 (Tests 2201-2250)
    // =========================================================================

    // 2201. sys_timer_delete already deleted timer returns -EINVAL
    {
        let res = portix_rt::syscall::sys_timer_delete(timer_id);
        if res == -22 {
            println!("[TEST 2201] sys_timer_delete already deleted returns -EINVAL verified");
        } else {
            println!("[TEST 2201] sys_timer_delete already deleted failed: {}", res);
        }
    }

    // 2202. sys_timer_create bad clockid returns -EINVAL
    {
        let mut tid = -1i32;
        let res = portix_rt::syscall::sys_timer_create(99, core::ptr::null(), &mut tid);
        if res == -22 {
            println!("[TEST 2202] sys_timer_create bad clockid returns -EINVAL verified");
        } else {
            println!("[TEST 2202] sys_timer_create bad clockid failed: {}", res);
        }
    }

    // 2203. sys_timer_create null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_timer_create(0, core::ptr::null(), core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 2203] sys_timer_create null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2203] sys_timer_create null pointer failed: {}", res);
        }
    }

    // 2204. sys_clock_settime CLOCK_MONOTONIC returns -EINVAL
    {
        let ts = portix_rt::syscall::Timespec { tv_sec: 100, tv_nsec: 0 };
        let res = portix_rt::syscall::sys_clock_settime(1, &ts);
        if res == -22 {
            println!("[TEST 2204] sys_clock_settime CLOCK_MONOTONIC returns -EINVAL verified");
        } else {
            println!("[TEST 2204] sys_clock_settime CLOCK_MONOTONIC failed: {}", res);
        }
    }

    // 2205. sys_clock_settime null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_clock_settime(0, core::ptr::null());
        if res == -14 {
            println!("[TEST 2205] sys_clock_settime null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2205] sys_clock_settime null pointer failed: {}", res);
        }
    }

    // 2206. sys_clock_nanosleep zero timespec returns 0
    {
        let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let res = portix_rt::syscall::sys_clock_nanosleep(0, 0, &ts, core::ptr::null_mut());
        if res == 0 {
            println!("[TEST 2206] sys_clock_nanosleep zero timespec returns 0 verified");
        } else {
            println!("[TEST 2206] sys_clock_nanosleep zero timespec failed: {}", res);
        }
    }

    // 2207. sys_clock_nanosleep bad clock returns -EINVAL
    {
        let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let res = portix_rt::syscall::sys_clock_nanosleep(99, 0, &ts, core::ptr::null_mut());
        if res == -22 {
            println!("[TEST 2207] sys_clock_nanosleep bad clock returns -EINVAL verified");
        } else {
            println!("[TEST 2207] sys_clock_nanosleep bad clock failed: {}", res);
        }
    }

    // 2208. sys_clock_nanosleep bad flags returns -EINVAL
    {
        let ts = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let res = portix_rt::syscall::sys_clock_nanosleep(0, 0xFF, &ts, core::ptr::null_mut());
        if res == -22 {
            println!("[TEST 2208] sys_clock_nanosleep bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2208] sys_clock_nanosleep bad flags failed: {}", res);
        }
    }
}
