#!/usr/bin/env python3
"""Controles negativos del monitor QMP y de su atribución a CR3/PID."""
import io
import json
import unittest
from types import SimpleNamespace
from unittest.mock import call, patch

if __package__:
    from . import probe_frames_b203 as s
    from . import safe_qmp as qmp
else:
    import probe_frames_b203 as s
    import safe_qmp as qmp


def package(value): return (json.dumps(value) + "\r\n").encode()


class FakeSocket:
    def __init__(self, responses):
        self.entry = io.BytesIO(b"".join(responses))
        self.sent = []
        self.path = None
    def __enter__(self): return self
    def __exit__(self, *args): return False
    def settimeout(self, value): self.timeout = value
    def connect(self, path): self.path = path
    def makefile(self, mode): return self.entry
    def sendall(self, data): self.sent.append(json.loads(data))


def socket_qmp(response, previous_cap=(), previous_query=()):
    return FakeSocket([package({"QMP": {}}), *[package(x) for x in previous_cap],
                        package({"return": {}, "id": "capacidad-t033"}),
                        *[package(x) for x in previous_query], package(response)])


class Tests(unittest.TestCase):
    def test_qmp_accepts_events_before_of_both_acks(self):
        sk = socket_qmp({"return": {"running": False}, "id": "consulta-t033"},
                        previous_cap=[{"event": "STOP"}], previous_query=[{"event": "RESUME"}])
        with patch.object(qmp.socket, "socket", return_value=sk):
            result = s.response_qmp(SimpleNamespace(qmp_path="/tmp/qmp-falso"), "query-status")
        self.assertEqual(result, {"running": False})
        self.assertEqual(sk.path, "/tmp/qmp-falso")
        self.assertEqual([x["id"] for x in sk.sent], ["capacidad-t033", "consulta-t033"])
        self.assertEqual(sk.sent[1]["execute"], "query-status")

    def test_qmp_no_accepts_error(self):
        sk = socket_qmp({"error": {"desc": "falló"}, "id": "consulta-t033"})
        with patch.object(qmp.socket, "socket", return_value=sk), self.assertRaises(ValueError):
            s.response_qmp(SimpleNamespace(qmp_path="falso"), "query-status")

    def test_qmp_no_accepts_json_malformed(self):
        sk = FakeSocket([package({"QMP": {}}), b"falso\n"])
        with patch.object(qmp.socket, "socket", return_value=sk), self.assertRaises(ValueError):
            s.response_qmp(SimpleNamespace(qmp_path="falso"), "query-status")

    def test_qmp_no_confuses_ack_of_other_id(self):
        sk = socket_qmp({"return": {}, "id": "otra-consulta"})
        with patch.object(qmp.socket, "socket", return_value=sk), self.assertRaises(ValueError):
            s.response_qmp(SimpleNamespace(qmp_path="falso"), "query-status")

    def test_qmp_no_accepts_greeting_false(self):
        sk = FakeSocket([package({"return": {}})])
        with patch.object(qmp.socket, "socket", return_value=sk), self.assertRaises(ValueError):
            s.response_qmp(SimpleNamespace(qmp_path="falso"), "query-status")

    def test_qmp_no_accepts_ack_of_capabilities_as_state(self):
        sk = FakeSocket([package({"QMP": {}}), package({"return": {}, "id": "capacidad-t033"}),
                          package({"return": {}, "id": "capacidad-t033"})])
        with patch.object(qmp.socket, "socket", return_value=sk), self.assertRaises(ValueError):
            s.response_qmp(SimpleNamespace(qmp_path="falso"), "query-status")

    def test_read_physical_requires_address_and_width(self):
        with patch.object(s, "response_qmp", return_value="0000000000001000: 0x0000000000005007\r\n") as query:
            self.assertEqual(s.read_physical(None, 0x1000, "gx"), 0x5007)
        query.assert_called_once_with(None, "human-monitor-command", {"command-line": "xp /1gx 0x1000"})

    def test_read_byte(self):
        with patch.object(s, "response_qmp", return_value="0000000000005000: 0xb7\r\n"):
            self.assertEqual(s.read_physical(None, 0x5000, "bx"), 183)

    def test_no_accept_other_address(self):
        with patch.object(s, "response_qmp", return_value="0000000000001008: 0x0000\r\n"), self.assertRaises(ValueError):
            s.read_physical(None, 0x1000, "gx")

    def test_no_accept_byte_of_16_bits(self):
        with patch.object(s, "response_qmp", return_value="0000000000001000: 0x01b7\r\n"), self.assertRaises(ValueError):
            s.read_physical(None, 0x1000, "bx")

    def test_no_accept_two_words(self):
        with patch.object(s, "response_qmp", return_value="0000000000001000: 0x1 0x2\r\n"), self.assertRaises(ValueError):
            s.read_physical(None, 0x1000, "gx")

    def test_command_stop_requires_state_paused(self):
        with patch.object(s, "response_qmp", side_effect=[{}, {"running": False, "status": "paused"}]) as query:
            s.change_pause(None, True)
        self.assertEqual(query.call_args_list, [call(None, "stop"), call(None, "query-status")])

    def test_command_stop_no_accepts_qemu_active(self):
        with patch.object(s, "response_qmp", side_effect=[{}, {"running": True}]), self.assertRaises(ValueError):
            s.change_pause(None, True)

    def test_command_cont_requires_state_active(self):
        with patch.object(s, "response_qmp", side_effect=[{}, {"running": True}]) as query:
            s.change_pause(None, False)
        self.assertEqual(query.call_args_list, [call(None, "cont"), call(None, "query-status")])

    def test_cr3_and_pid_of_leader_unambiguous(self):
        t = ("PROC: create PID=5 name='/usr/local/t033smp' entry=0x123 cr3=0x4D56000\n"
             "[R3] enter PID=5 name='/usr/local/t033smp' entry=0x123\n")
        self.assertEqual(s.cr3_of_leader(t), 0x4d56000)
        with self.assertRaises(ValueError): s.cr3_of_leader(t.replace("enter PID=5", "enter PID=6"))
        with self.assertRaises(ValueError): s.cr3_of_leader(t + t.splitlines()[0] + "\n")

    def test_walk_table_uses_reads_physical_and_cache(self):
        va = 0x12345000
        indices = [(va >> n) & 511 for n in (39, 30, 21, 12)]
        mem = {0x1000 + indices[0]*8: 0x2007, 0x2000 + indices[1]*8: 0x3007,
               0x3000 + indices[2]*8: 0x4007, 0x4000 + indices[3]*8: 0x5007,
               0x4000 + (indices[3]+1)*8: 0x6007, 0x4000 + (indices[3]+2)*8: 0x7007}
        addresses = {"a": va, "b": va + 4096, "c": va + 8192}
        def read(_, d, width): return mem[d] if width == "gx" else {0x5000: 49, 0x6000: 183, 0x7000: 195}[d]
        with patch.object(s, "read_physical", side_effect=read) as function:
            c = s.capture_phase(None, 0x1000, addresses)
        self.assertEqual((c["a"]["fisica"], c["b"]["fisica"], c["c"]["fisica"]), (0x5000, 0x6000, 0x7000))
        self.assertEqual(function.call_count, 9)


if __name__ == "__main__":
    unittest.main(verbosity=2)
