#!/usr/bin/env python3
"""El ejecutor general no debe confundir eventos QMP o acuses de capacidades."""
import json
import unittest
from unittest.mock import patch

if __package__:
    from . import safe_qmp as q
    from .headless_runner import PortixHeadlessRunner
    from .test_probe_frames_b203 import FakeSocket, package, socket_qmp
else:
    import safe_qmp as q
    from headless_runner import PortixHeadlessRunner
    from test_probe_frames_b203 import FakeSocket, package, socket_qmp


def runner():
    obj = object.__new__(PortixHeadlessRunner)
    obj.qmp_path = "/tmp/qmp-falso"
    return obj


class QMPGeneral(unittest.TestCase):
    def test_event_before_of_capabilities_no_forges_ack_of_command(self):
        sk = socket_qmp({"error": {"class": "GenericError", "desc": "desconocido"}, "id": "consulta-t033"},
                        previous_cap=[{"event": "STOP"}])
        with patch.object(q.socket, "socket", return_value=sk):
            response = runner().qmp("comando-invalido")
        self.assertTrue(response.startswith(b"ERR "))
        with self.assertRaises((ValueError, UnicodeError)):
            json.loads(response.decode())

    def test_human_monitor_keeps_json_and_content(self):
        sk = socket_qmp({"return": "CPU#0\r\nRIP=123\r\n", "id": "consulta-t033"},
                        previous_query=[{"event": "RESUME"}])
        with patch.object(q.socket, "socket", return_value=sk):
            r = runner().qmp("human-monitor-command", {"command-line": "info registers -a"})
        self.assertEqual(json.loads(r), {"return": "CPU#0\r\nRIP=123\r\n"})
        self.assertEqual(sk.sent[-1]["arguments"], {"command-line": "info registers -a"})

    def test_qmp_malformado_no_da_return(self):
        sk = FakeSocket([package({"QMP": {}}), package({"return": {}, "id": "capacidad-t033"}),
                          package({"return": {}, "id": "capacidad-t033"})])
        with patch.object(q.socket, "socket", return_value=sk):
            response = runner().qmp("trace-event-set-state", {"name": "ide_status_read", "enable": True})
        self.assertTrue(response.startswith(b"ERR "))

    def test_return_empty_requires_id_of_command_real(self):
        sk = socket_qmp({"return": {}, "id": "consulta-t033"}, previous_cap=[{"event": "STOP"}])
        with patch.object(q.socket, "socket", return_value=sk):
            response = runner().qmp("trace-event-set-state", {"name": "ide_status_read", "enable": True})
        self.assertEqual(json.loads(response), {"return": {}})
        self.assertEqual(sk.sent[-1]["id"], "consulta-t033")

    def test_connection_drop_returns_error_no_success(self):
        with patch.object(q.socket, "socket", side_effect=OSError("sin conexión")):
            self.assertTrue(runner().qmp("query-status").startswith(b"ERR "))

    def test_without_return_explicit_rejects(self):
        sk = socket_qmp({"id": "consulta-t033"})
        with patch.object(q.socket, "socket", return_value=sk):
            self.assertTrue(runner().qmp("query-status").startswith(b"ERR "))


if __name__ == "__main__":
    unittest.main(verbosity=2)
