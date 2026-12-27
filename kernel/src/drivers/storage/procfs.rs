// drivers/storage/procfs.rs — PORTIX Virtual Process Filesystem (/proc)
//
// Provee la infraestructura de pseudo-sistema de archivos /proc para inspección
// de métricas globales del sistema (versión, tiempo activo, memoria, cpu, montajes,
// módulos) y estado detallado de procesos (/proc/<pid>/stat, status, cmdline)
// y alias contextual (/proc/self).

#![allow(dead_code)]

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::process::{self, ProcFileType, ProcessState};
use crate::syscall::Stat;

// Submódulos separados de este fichero (T-263); se reexportan enteros.
mod content;
mod reports;
pub use content::*;
use reports::*;

/// Comprueba si la ruta pertenece a la jerarquía de procfs.
pub fn is_procfs_path(path: &str) -> bool {
    path == "/proc" || path == "/proc/" || path.starts_with("/proc/")
}

/// Resuelve una ruta /proc a su tipo correspondiente y si es un directorio.
pub fn resolve_proc_path(path: &str) -> Option<(ProcFileType, bool)> {
    if !is_procfs_path(path) {
        return None;
    }
    let p = path.trim_end_matches('/');
    if p == "/proc" || p.is_empty() {
        return Some((ProcFileType::Directory(0), true));
    }
    let rel = &p[6..]; // Salta "/proc/"
    if rel == "sys" {
        return Some((ProcFileType::SysDirectory(0), true));
    }
    if rel == "sys/portix" {
        return Some((ProcFileType::SysDirectory(1), true));
    }
    if rel == "net" {
        return Some((ProcFileType::SysDirectory(2), true));
    }
    if rel == "sys/vm" {
        return Some((ProcFileType::SysDirectory(3), true));
    }
    if rel == "sys/vm/dirty_expire_centisecs" {
        return Some((ProcFileType::DirtyExpire, false));
    }
    if rel == "sys/vm/drop_caches" {
        return Some((ProcFileType::DropCaches, false));
    }
    if rel == "sys/portix/pipe_poll_us" {
        return Some((ProcFileType::PipePollUs, false));
    }
    if rel == "sys/portix/keyboard" {
        return Some((ProcFileType::Keymap, false));
    }
    if rel == "sys/portix/abi" {
        return Some((ProcFileType::AbiMode, false));
    }
    if rel == "sys/portix/bkl_free" {
        return Some((ProcFileType::BklFree, false));
    }
    if rel == "sys/portix/console_batch_us" {
        return Some((ProcFileType::ConsoleBatchUs, false));
    }
    if rel == "sys/portix/life_profile" {
        return Some((ProcFileType::LifeProfile, false));
    }
    if rel == "net/tcp" {
        return Some((ProcFileType::NetTcp, false));
    }
    if rel == "net/dev" {
        return Some((ProcFileType::NetDev, false));
    }
    if rel == "net/driver" {
        return Some((ProcFileType::NetDriver, false));
    }
    if rel == "sys/portix/serial_trace" {
        return Some((ProcFileType::SerialTrace, false));
    }
    if rel == "sys/portix/process_traces" {
        return Some((ProcFileType::ProcessTraces, false));
    }
    if rel == "version" {
        return Some((ProcFileType::Version, false));
    }
    if rel == "uptime" {
        return Some((ProcFileType::Uptime, false));
    }
    if rel == "meminfo" {
        return Some((ProcFileType::Meminfo, false));
    }
    if rel == "cpuinfo" {
        return Some((ProcFileType::Cpuinfo, false));
    }
    if rel == "smp" {
        return Some((ProcFileType::Smp, false));
    }
    if rel == "smp_stress" {
        return Some((ProcFileType::SmpStress, false));
    }
    if rel == "virtio_console" {
        return Some((ProcFileType::VirtioConsole, false));
    }
    if rel == "disk_profile" {
        return Some((ProcFileType::DiskProfile, false));
    }
    if rel == "exec_profile" {
        return Some((ProcFileType::ExecProfile, false));
    }
    if rel == "diskstats" {
        return Some((ProcFileType::Diskstats, false));
    }
    if rel == "loadavg" {
        return Some((ProcFileType::Loadavg, false));
    }
    if rel == "mounts" {
        return Some((ProcFileType::Mounts, false));
    }
    if rel == "modules" {
        return Some((ProcFileType::Modules, false));
    }
    if rel == "stat" {
        return Some((ProcFileType::Stat, false));
    }
    if rel == "nvme" || rel == "nvme_status" {
        return Some((ProcFileType::NvmeStatus, false));
    }
    if rel == "pipes" || rel == "pipe" {
        return Some((ProcFileType::PipesStatus, false));
    }
    if rel == "ipc" {
        return Some((ProcFileType::IpcStatus, false));
    }
    if rel == "signals" || rel == "sigaction" {
        return Some((ProcFileType::SignalsStatus, false));
    }
    if rel == "syscalls" || rel == "trace" || rel == "syscall_trace" {
        return Some((ProcFileType::SyscallTrace, false));
    }
    if rel == "profiler" || rel == "profile" {
        return Some((ProcFileType::CpuProfiler, false));
    }
    if rel == "frames" || rel == "cow" {
        return Some((ProcFileType::Frames, false));
    }
    if rel == "reclamacion" || rel == "reclaim" {
        return Some((ProcFileType::Reclamation, false));
    }
    if rel == "dbg" || rel == "debug" {
        return Some((ProcFileType::DebugChannel, false));
    }
    if rel == "abi" || rel == "abi_freeze" {
        return Some((ProcFileType::AbiFreeze, false));
    }
    if rel == "certification" || rel == "certify" {
        return Some((ProcFileType::Certification, false));
    }
    if rel == "self" {
        let cur = process::current_pid();
        return Some((ProcFileType::Directory(cur), true));
    }
    if rel == "self/stat" {
        let cur = process::current_pid();
        return Some((ProcFileType::ProcessStat(cur), false));
    }
    if rel == "self/status" {
        let cur = process::current_pid();
        return Some((ProcFileType::ProcessStatus(cur), false));
    }
    if rel == "self/mounts" {
        return Some((ProcFileType::Mounts, false));
    }
    if rel == "self/mountinfo" {
        return Some((ProcFileType::MountInfo, false));
    }
    if rel == "self/mount_reason" {
        return Some((ProcFileType::MountReason(process::current_pid()), false));
    }
    if rel == "self/cmdline" {
        let cur = process::current_pid();
        return Some((ProcFileType::ProcessCmdline(cur), false));
    }

    // Comprobar <pid> o <pid>/<archivo>
    if let Some(slash_pos) = rel.find('/') {
        let pid_str = &rel[..slash_pos];
        let sub = &rel[slash_pos + 1..];
        let pid = pid_str.parse::<u64>().ok()?;
        if process::get_process_snapshot(pid).is_none() {
            return None;
        }
        match sub {
            "stat" => Some((ProcFileType::ProcessStat(pid), false)),
            "status" => Some((ProcFileType::ProcessStatus(pid), false)),
            "cmdline" => Some((ProcFileType::ProcessCmdline(pid), false)),
            "maps" => Some((ProcFileType::ProcessMaps(pid), false)),
            "mounts" => Some((ProcFileType::Mounts, false)),
            "mountinfo" => Some((ProcFileType::MountInfo, false)),
            "mount_reason" => Some((ProcFileType::MountReason(pid), false)),
            "symbols" | "symtab" => Some((ProcFileType::ProcessSymbols(pid), false)),
            _ => None,
        }
    } else {
        let pid = rel.parse::<u64>().ok()?;
        if process::get_process_snapshot(pid).is_some() {
            Some((ProcFileType::Directory(pid), true))
        } else {
            None
        }
    }
}

/// Nombre canónico de un nodo de la suite de desarrollo (para escritura).
pub fn node_name(ft: ProcFileType) -> &'static str {
    match ft {
        ProcFileType::SyscallTrace => "syscalls",
        ProcFileType::SerialTrace => "serial_trace",
        ProcFileType::ProcessTraces => "process_traces",
        ProcFileType::DirtyExpire => "dirty_expire_centisecs",
        ProcFileType::DropCaches => "drop_caches",
        ProcFileType::PipePollUs => "pipe_poll_us",
        ProcFileType::Keymap => "keyboard",
        ProcFileType::AbiMode => "abi",
        ProcFileType::BklFree => "bkl_free",
        ProcFileType::ConsoleBatchUs => "console_batch_us",
        ProcFileType::LifeProfile => "life_profile",
        ProcFileType::CpuProfiler => "profiler",
        ProcFileType::Frames => "frames",
        ProcFileType::Reclamation => "reclamacion",
        ProcFileType::DebugChannel => "dbg",
        ProcFileType::IpcStatus => "ipc",
        _ => "",
    }
}

/// Lista el contenido de un directorio en /proc para getdents.
pub fn list_proc_dir(path: &str) -> Vec<(String, bool)> {
    let mut entries = Vec::new();
    let p = path.trim_end_matches('/');
    if p == "/proc" || p.is_empty() {
        entries.push((String::from("."), true));
        entries.push((String::from(".."), true));
        entries.push((String::from("version"), false));
        entries.push((String::from("uptime"), false));
        entries.push((String::from("meminfo"), false));
        entries.push((String::from("cpuinfo"), false));
        entries.push((String::from("smp"), false));
        entries.push((String::from("smp_stress"), false));
        entries.push((String::from("loadavg"), false));
        entries.push((String::from("virtio_console"), false));
        entries.push((String::from("diskstats"), false));
        entries.push((String::from("disk_profile"), false));
        entries.push((String::from("exec_profile"), false));
        entries.push((String::from("mounts"), false));
        entries.push((String::from("modules"), false));
        entries.push((String::from("stat"), false));
        entries.push((String::from("sys"), true));
        entries.push((String::from("net"), true));
        entries.push((String::from("nvme"), false));
        entries.push((String::from("pipes"), false));
        entries.push((String::from("ipc"), false));
        entries.push((String::from("signals"), false));
        entries.push((String::from("syscalls"), false));
        entries.push((String::from("profiler"), false));
        entries.push((String::from("frames"), false));
        entries.push((String::from("reclamacion"), false));
        entries.push((String::from("dbg"), false));
        entries.push((String::from("abi"), false));
        entries.push((String::from("certification"), false));
        entries.push((String::from("self"), true));
        for pid in process::get_all_active_pids() {
            entries.push((format!("{}", pid), true));
        }
    } else if p == "/proc/sys" {
        entries.push((String::from("."), true));
        entries.push((String::from(".."), true));
        entries.push((String::from("portix"), true));
        entries.push((String::from("vm"), true));
    } else if p == "/proc/net" {
        entries.push((String::from("."), true));
        entries.push((String::from(".."), true));
        entries.push((String::from("tcp"), false));
        entries.push((String::from("dev"), false));
    } else if p == "/proc/sys/portix" {
        entries.push((String::from("."), true));
        entries.push((String::from(".."), true));
        entries.push((String::from("serial_trace"), false));
        entries.push((String::from("process_traces"), false));
        entries.push((String::from("pipe_poll_us"), false));
        entries.push((String::from("bkl_free"), false));
        entries.push((String::from("console_batch_us"), false));
        entries.push((String::from("life_profile"), false));
        entries.push((String::from("keyboard"), false));
        entries.push((String::from("abi"), false));
    } else if p == "/proc/sys/vm" {
        entries.push((String::from("."), true));
        entries.push((String::from(".."), true));
        entries.push((String::from("dirty_expire_centisecs"), false));
        entries.push((String::from("drop_caches"), false));
    } else if p == "/proc/self" || p.starts_with("/proc/") {
        let rel = &p[6..];
        let valid = if rel == "self" {
            true
        } else if let Ok(pid) = rel.parse::<u64>() {
            process::get_process_snapshot(pid).is_some()
        } else {
            false
        };
        if valid {
            entries.push((String::from("."), true));
            entries.push((String::from(".."), true));
            entries.push((String::from("stat"), false));
            entries.push((String::from("status"), false));
            entries.push((String::from("cmdline"), false));
            entries.push((String::from("maps"), false));
            entries.push((String::from("symbols"), false));
            entries.push((String::from("mounts"), false));
            entries.push((String::from("mountinfo"), false));
            entries.push((String::from("mount_reason"), false));
        }
    }
    entries
}

/// Obtiene los metadatos Stat de una entrada en /proc.
pub fn stat_proc(path: &str) -> Result<Stat, i32> {
    let mut st = Stat::default();
    let (ft, is_dir) = match resolve_proc_path(path) {
        Some(x) => x,
        None => return Err(-2), // -ENOENT
    };
    if is_dir {
        st.st_mode = 0o040555; // S_IFDIR | 0555
        st.st_nlink = 2;
        st.st_size = 0;
    } else {
        let content = generate_content(ft);
        st.st_mode = if matches!(ft, ProcFileType::SerialTrace | ProcFileType::ProcessTraces | ProcFileType::DirtyExpire | ProcFileType::DropCaches | ProcFileType::PipePollUs | ProcFileType::Keymap | ProcFileType::AbiMode | ProcFileType::BklFree | ProcFileType::ConsoleBatchUs | ProcFileType::LifeProfile | ProcFileType::IpcStatus) { 0o100644 } else { 0o100444 };
        st.st_nlink = 1;
        st.st_size = content.len() as i64;
    }
    st.st_blksize = 512;
    st.st_blocks = (st.st_size + 511) / 512;
    Ok(st)
}


