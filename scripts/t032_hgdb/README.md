# T-032 host-GDB SRST injection harness

**This is a deliberately destructive host-side QEMU intervention, not a test
for naturally occurring failures, not hardware emulation validation, and not
an ATA hardware certification.** Run only against disposable images under
`build/dist/`; the runner creates and removes a private QEMU overlay/copy.

## Binary pin and offsets

`scripts/t032_hgdb/qemu-system-x86_64` hashes `/usr/bin/qemu-system-x86_64`
by default, or `T032_QEMU_BIN` if running an extracted copy, and refuses to
invoke GDB unless SHA-256 equals
`d3c1a558ad220e77a4412048c8d96b44f8c2b41c7ad2a4ecfe522a4b122fe067` (the
Debian QEMU 10.0.13 binary used for the preserved experiment). The expected
SHA is fixed in code and cannot be overridden. It also permits only the two
checked-in GDB command files. The wrapper is meant to be placed first in
`PATH`; it then invokes host GDB with the pinned QEMU as its inferior.

The scripts rely on internal, non-API implementation details verified for
that binary: `ide_ctrl_write+0x98` skips the replayed reset callback by
advancing RIP five bytes; IDEBus `unit` is at `+0x850`; master STATUS at
`+0x321`; slave STATUS at `+0x6f9`; a callback is rescheduled using the saved
`ctx`, `callback`, and bus arguments. The stale-ATAPI variant writes a
synthetic old signature and slave selection into offsets `+0x6ec`, `+0x6f0`,
`+0x6f1`, `+0x6f2`, and `+0x6f8`. These offsets are QEMU-private structure
layout, not an ABI. A different binary must not be used by changing only the
hash; re-audit its symbols, disassembly, register arguments, structures, and
callback semantics first.

## Running

Use a new evidence label each time. The image must be a disposable image under
`build/dist/` and its full SHA must be supplied:

```sh
python3 scripts/probe_t032_hgdb.py \
  --img build/dist/t032-ab-v3.img \
  --sha256 672d51a6da199dbcc10e23aacfa1701d183d7cd96b33d9fa27b75c56fd1dc7a8 \
  --label reproducible-v3 \
  --injection atapi-signature
```

`--injection race` artificially delays the SRST callback until eight device
selections or premature IDENTIFY. `--injection atapi-signature` additionally seeds
a stale ATAPI signature in the selected absent slave; it is a deliberately
adversarial simulation of stale taskfile state, not evidence that real hardware
has that state. If QEMU is extracted rather than installed, set `T032_QEMU_BIN`
to the extracted binary, `T032_QEMU_DATA_DIR` to its QEMU data directory,
`T032_QEMU_BIOS` to the SeaBIOS binary, and `LD_LIBRARY_PATH` for its libraries;
the binary still must match the fixed SHA. The runner uses the T-032 headless harness, checks that the
image SHA is unchanged, saves the serial and full IDE trace, and asks its own
QEMU to exit with QMP `quit` before the GDB inferior and private disk are
closed. If QMP shutdown fails, it terminates only descendants of its own
wrapper process.

Host GDB changes controller state, registers, and callback timing. Do not
label an induced failure or success “natural,” do not pool it with the 20
ordinary A/B starts, and do not infer a physical timing interval from the
number of selections. The `ide_bus_exec_cmd` trace event means command dispatch
was reached; in QEMU it is emitted before the handler's BUSY/DRQ guards and is
not proof the IDENTIFY handler executed.

## Preserved outcomes

- The ordinary race injection: base deliberately entered degraded mode; v2
  and v3 reached ATA/ext2/init after callback release. This only demonstrates
  behavior under that exact injection.
- The synthetic stale-ATAPI test: v2 accepted a stale signature and entered
  degraded mode; v3 retried through callback release and reached init. This
  exposed a false-positive in v2's STATUS=0 signature check and motivated the
  unmerged experimental v3 change.
- The independent naturally traced QEMU failure and the 10/10 base, 10/10 v2
  loaded A/B results remain separate observations. They do not establish that
  v3 fixes the historical or physical-device problem.
