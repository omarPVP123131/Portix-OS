//! Los discos del arranque: los registra (IDE, ATAPI, SATA y NVMe), monta la FAT y busca la
//! raíz ext2 (el ramdisk de la ISO primero), y arranca la red.
//!
//! Separado de `main.rs` sin cambios en el código (T-266).

use alloc::boxed::Box;
use crate::drivers::serial;
use crate::drivers::storage::traits::BlockDevice;
use crate::drivers::storage::ata::DriveType;
use crate::drivers::storage::{ata, atapi, fat32, registry};

/// Registra los discos del bus ATA ya descubierto y los demás, y monta `/`, `/boot` y la red.
pub fn mount_disks(ata_bus_boot: ata::AtaBus) {
    let mut mount_ok = false;


    {
        let bus = ata_bus_boot;
        ata::log_drives(&bus);

        // Cachear info del Primary0 para comandos sin re-escanear hardware
        if let Some(info) = bus.info(ata::DriveId::Primary0) {
            ata::store_primary_drive_info(*info);
        }

        // [T-009] Esquema A/B REAL. Va AQUI y no antes: necesita el cache de
        // Primary0 que se acaba de poblar, y debe ocurrir antes de montar la
        // raiz, para contar el intento incluso si el montaje falla.
        crate::drivers::storage::ab_slot::init_boot();

        // Registrar todos los drives en el DeviceRegistry
        for info in bus.iter() {
            let dev: Box<dyn BlockDevice> = if info.kind == DriveType::Atapi {
                Box::new(atapi::AtapiDrive::new(*info))
            } else {
                Box::new(ata::AtaDrive::from_info(*info))
            };
            registry::register_device(dev);
        }
        // Discos SATA (AHCI): VirtualBox y el hardware actual los ponen ahí.
        for disco in crate::drivers::storage::ahci::sata_disks() {
            if let Some(id) = registry::register_device(Box::new(disco)) {
                serial::write_str("[AHCI] disco SATA registrado como device=");
                serial::write_usize(id);
                serial::write_str("\n");
            }
        }
        // [T-209] Cada namespace NVMe es un disco más: /dev/nvme<c>n<n>, la
        // misma E/S que un SATA, y puede llevar la raíz.
        for disco in crate::drivers::storage::nvme::nvme_disks() {
            let (kind, sectores, bloque) = (disco.device_info().kind, disco.total_sectors(), disco.logical_block());
            if let Some(id) = registry::register_device(Box::new(disco)) {
                let _linea = crate::drivers::serial::block();
                serial::write_str("[NVME] namespace registrado como device=");
                serial::write_usize(id);
                if let DriveType::Nvme { controller, namespace: espacio } = kind {
                    serial::write_str(" nombre=nvme");
                    serial::write_u32(controller as u32);
                    serial::write_str("n");
                    serial::write_u32(espacio);
                }
                serial::write_str(" sectores_512=");
                serial::write_u64(sectores);
                serial::write_str(" bloque_nativo=");
                serial::write_u32(bloque);
                serial::write_str("\n");
            }
        }

        // Montar FAT32 o formatear si no existe (usa device 0 = Primary0)
        let dev0_kind = registry::with_device(0, |d| d.map(|d| d.device_info().kind));

        // Si device 0 es ATAPI (CD-ROM), mostrar guía en vez de montar/formatear
        if let Some(DriveType::Atapi) = dev0_kind {
            serial::log_level(serial::Level::Info, "BOOT",
                "Boot desde CD-ROM detectado. Ejecuta 'install' para instalar PORTIX en disco duro.");
        }

        serial::write_str("[FS] dev0_kind=");
        serial::write_usize(match dev0_kind { Some(DriveType::Ata) => 1, Some(DriveType::Atapi) => 2, Some(DriveType::RamDisk) => 3, Some(DriveType::Nvme { .. }) => 4, None => 0 });
        serial::write_str("\n");
        // [T-209] También si el disco 0 es un NVMe (arranque sólo desde NVMe).
        if dev0_kind.map_or(false, |k| k.is_disk()) {
            serial::write_str("[FS] Attempting FAT32 mount...\n");
            registry::with_device(0, |d| {
                if let Some(drive) = d {
                    serial::write_str("[FS] Got drive, mounting...\n");
                    let mut mbr = [0u8; 512];
                    if drive.read_sectors(0, 1, &mut mbr).is_ok() {
                        serial::write_str("[FS] MBR read OK, sig=");
                        serial::write_hex(mbr[510] as usize);
                        serial::write_hex(mbr[511] as usize);
                        serial::write_str("\n");
                        let is_gpt = crate::drivers::storage::gpt::is_gpt_disk(&mbr);
                        if is_gpt {
                            serial::write_str("[FS] GPT protective MBR detectado\n");
                        } else {
                            serial::write_str("[FS] P1 type=");
                            serial::write_hex(mbr[0x1BE+4] as usize);
                            serial::write_str(" P2 type=");
                            serial::write_hex(mbr[0x1CE+4] as usize);
                            serial::write_str("\n");
                        }
                    }
                    if let Ok(_) = fat32::Fat32Volume::mount(drive) {
                        mount_ok = true;
                        serial::log("FS", "FAT32 montado correctamente");
                    } else {
                        serial::log("FS", "FAT32 no encontrado en particion");
                    }
                }
            });
            serial::write_str("[FS] mount_ok=");
            serial::write_usize(mount_ok as usize);
            serial::write_str("\n");
        }
        // Buscar ext2 en cualquier disco registrado (IDE, SATA o [T-209] NVMe).
        // En arranque desde CD, device 0 puede ser ATAPI y el disco instalado
        // quedar en Primary1.
        let mut root_ext2_mounted = false;
        // Arranque desde ISO: el cargador dejó la raíz ext2 en RAM (módulo
        // MODULE_ROOTFS). Tiene prioridad sobre cualquier disco: es el sistema
        // con el que se arrancó.
        if let Some(rd) = crate::drivers::storage::ramdisk::register_from_bootinfo() {
            let n = registry::with_device(rd, |d| d.map(|d| d.total_sectors()).unwrap_or(0));
            match crate::fs::ext2::Ext2::mount_on(rd, 0, n) {
                Ok(fs) => {
                    let caja: alloc::boxed::Box<dyn crate::fs::FileSystem> = alloc::boxed::Box::new(fs);
                    if crate::drivers::storage::vfs::mount_generic("/", crate::drivers::storage::vfs::FsType::Ext2, caja) {
                        crate::drivers::storage::vfs::set_source("/", "/dev/ram0");
                        crate::drivers::storage::vfs::set_root_device(rd, 0, n);
                        { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                            serial::write_str("[EXT2] montado en / (raiz): ramdisk de la ISO device=");
                            serial::write_usize(rd);
                            serial::write_str("\n");
                        }
                        root_ext2_mounted = true;
                    }
                }
                Err(m) => {
                    { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                        serial::write_str("[EXT2] ramdisk de la ISO no montado: ");
                        serial::write_str(m);
                        serial::write_str("\n");
                    }
                }
            }
        }
        for ext2_device_id in 0..registry::device_count() {
            if root_ext2_mounted { break; }
            let kind = registry::with_device(ext2_device_id, |d| d.map(|d| d.device_info().kind));
            if !kind.map_or(false, |k| k.is_disk()) { continue; }
            let Some((lba, n)) = crate::fs::ext2::find_partition_on(ext2_device_id) else { continue; };
            match crate::fs::ext2::Ext2::mount_on(ext2_device_id, lba, n) {
                Ok(fs) => {
                    let (bs, bt, bl, it, il) = fs.summary();
                    let caja: alloc::boxed::Box<dyn crate::fs::FileSystem> = alloc::boxed::Box::new(fs);
                    if crate::drivers::storage::vfs::mount_generic("/", crate::drivers::storage::vfs::FsType::Ext2, caja) {
                        let disco = (b'a' + ext2_device_id.min(25) as u8) as char;
                        // [T-090] El nodo de la partición (`/dev/sda3`), el mismo de /dev.
                        let origen = crate::drivers::storage::blocks::name_of(ext2_device_id, lba)
                            .map(|n| alloc::format!("/dev/{}", n))
                            .unwrap_or_else(|| alloc::format!("/dev/sd{}", disco));
                        crate::drivers::storage::vfs::set_source("/", &origen);
                        crate::drivers::storage::vfs::set_root_device(ext2_device_id, lba, n);
                        { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                            serial::write_str("[EXT2] montado en / (raiz): device=");
                            serial::write_usize(ext2_device_id);
                            serial::write_str(" lba=");
                            serial::write_usize(lba as usize);
                            serial::write_str(" bloque=");
                            serial::write_usize(bs as usize);
                            serial::write_str(" bloques=");
                            serial::write_usize(bt as usize);
                            serial::write_str(" libres=");
                            serial::write_usize(bl as usize);
                            serial::write_str(" inodos=");
                            serial::write_usize(it as usize);
                            serial::write_str(" libres=");
                            serial::write_usize(il as usize);
                            serial::write_str(" origen=");
                            serial::write_str(&origen);
                            serial::write_str("\n");
                        }
                        // La FAT de arranque es la del disco de la raíz: el 0 en el
                        // arranque de siempre; [T-209] otro si la raíz va en un NVMe
                        // (el 0 puede ser el lector de CD que QEMU pone por defecto).
                        let fat_ok = if ext2_device_id == 0 { mount_ok } else {
                            registry::with_device(ext2_device_id, |d| d.map_or(false, |d| fat32::Fat32Volume::mount(d).is_ok()))
                        };
                        if fat_ok {
                            let fat = alloc::boxed::Box::new(crate::fs::fat_adapter::FatReadOnly::new(ext2_device_id));
                            if crate::drivers::storage::vfs::mount_generic("/boot", crate::drivers::storage::vfs::FsType::Fat32, fat) {
                                serial::log("FS", "FAT de arranque montada en /boot (solo lectura)");
                            }
                        }
                        root_ext2_mounted = true;
                        break;
                    } else {
                        serial::log("EXT2", "sin hueco en la tabla de montajes");
                    }
                }
                Err(m) => {
                    { let _linea = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                        serial::write_str("[EXT2] no montado en device=");
                        serial::write_usize(ext2_device_id);
                        serial::write_str(": ");
                        serial::write_str(m);
                        serial::write_str("\n");
                    }
                }
            }
        }
        if !root_ext2_mounted {
            serial::log("EXT2", "sin particion ext2 en los discos (IDE, SATA ni NVMe)");
        } else {
            crate::system::dmesg::aplicar_interruptor();
        }
        serial::write_str("[FS] After mount block, mount_ok=");
        serial::write_usize(mount_ok as usize);
        serial::write_str("\n");

        // [T-001] Antes, si la FAT no montaba, el nucleo FORMATEABA el disco 0
        // (`mkfs::auto_format`) y listaba /bin /home /etc por el serie. Un
        // nucleo no destruye datos para arrancar: eliminado. Sin FAT no hay
        // /boot; sin ext2 no hay raiz (modo degradado explicito mas abajo).
        crate::net::init();
    }
}
