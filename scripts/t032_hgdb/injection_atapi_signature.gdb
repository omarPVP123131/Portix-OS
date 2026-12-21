set pagination off
set confirm off
set breakpoint pending off
set print thread-events off
set debuginfod enabled off
set logging overwrite on
set logging redirect on
set logging enabled on
set $armed = 0
set $pending = 0
set $attempts = 0
set $bus = (unsigned long)0
break ide_ctrl_write
commands 1
  silent
  if $esi == 0x3f6 && $edx == 6 && $armed == 0
    set $bus = (unsigned long)$rdi
    printf "INJECT ctrl unit_before=%u raw_master=%02x raw_slave=%02x\n", *(unsigned char*)($bus+0x850), *(unsigned char*)($bus+0x321), *(unsigned char*)($bus+0x6f9)
    set *(unsigned char*)($bus+0x850) = 1
    set *(unsigned int*)($bus+0x6ec) = 1
    set *(unsigned char*)($bus+0x6f0) = 1
    set *(unsigned char*)($bus+0x6f1) = 0x14
    set *(unsigned char*)($bus+0x6f2) = 0xEB
    set *(unsigned char*)($bus+0x6f8) = 0xB0
    printf "INJECT force_absent_slave_with_stale_atapi unit=%u count=%02x sector=%02x mid=%02x hi=%02x head=%02x\n", *(unsigned char*)($bus+0x850), *(unsigned char*)($bus+0x6ec), *(unsigned char*)($bus+0x6f0), *(unsigned char*)($bus+0x6f1), *(unsigned char*)($bus+0x6f2), *(unsigned char*)($bus+0x6f8)
    set $armed = 1
  end
  continue
end
break *(ide_ctrl_write+0x98)
commands 2
  silent
  if $armed == 1 && (unsigned long)$rbx == $bus && $bpl == 6
    set $ctx = $rdi
    set $callback = $rsi
    set $saved_bus = (unsigned long)$rdx
    if $saved_bus != $bus
      printf "ERROR bus arguments differ\n"
      quit 2
    end
    printf "INJECT skip_callback unit=%u master=%02x slave=%02x\n", *(unsigned char*)($bus+0x850), *(unsigned char*)($bus+0x321), *(unsigned char*)($bus+0x6f9)
    set $rip = $rip + 5
    set $pending = 1
    enable 3
    enable 4
    disable 1
    disable 2
  end
  continue
end
break ide_ioport_write
commands 3
  silent
  if $pending == 1 && (unsigned long)$rdi == $bus && $esi == 0x1f6
    set $attempts = $attempts + 1
    printf "INJECT select=%u val=%02x unit=%u master=%02x slave=%02x\n", $attempts, $edx, *(unsigned char*)($bus+0x850), *(unsigned char*)($bus+0x321), *(unsigned char*)($bus+0x6f9)
    if $attempts == 8
      printf "INJECT release_after_8_selects\n"
      set $pending = 0
      disable 3
      disable 4
      call (void)replay_bh_schedule_oneshot_event((void*)$ctx, (void*)$callback, (void*)$bus)
      printf "INJECT release_scheduled\n"
    end
  end
  continue
end
disable 3
break ide_bus_exec_cmd
commands 4
  silent
  if $pending == 1 && (unsigned long)$rdi == $bus && $esi == 0xec
    printf "INJECT release_at_early_identify unit=%u attempts=%u master=%02x slave=%02x\n", *(unsigned char*)($bus+0x850), $attempts, *(unsigned char*)($bus+0x321), *(unsigned char*)($bus+0x6f9)
    set $pending = 0
    disable 3
    disable 4
    call (void)replay_bh_schedule_oneshot_event((void*)$ctx, (void*)$callback, (void*)$bus)
    printf "INJECT release_scheduled\n"
  end
  continue
end
disable 4
run
