#
# Copyright 2025 Stéphane Berruer
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.
#
"""Vérifications du modèle de mesure et de l'interopérabilité Modbus TCP."""

import math
from pathlib import Path
import struct
import unittest

from pymodbus.client import AsyncModbusTcpClient
from pymodbus.constants import ExcCodes
from pymodbus.server import ModbusTcpServer

from meters import Meter, Point, Profile, load_meters
from server import atelier_device, meter_device, unavailable_device


def decode(words, format):
    return struct.unpack('>' + format, struct.pack('>' + 'H' * len(words), *words))[0]


class ConfigTests(unittest.TestCase):
    def test_orders_preserve_the_driver_word_layout(self):
        for order, expected in {
            'BE': [0x0102, 0x0304], 'LE': [0x0304, 0x0102],
            'BE_SWAP': [0x0201, 0x0403], 'LE_SWAP': [0x0403, 0x0201],
        }.items():
            point = Point('HR', 0, 'UINT32', order, None, None)
            self.assertEqual(point.encode(0x01020304), expected)

    def test_load_integral_accumulates_a_full_cycle(self):
        for mode, expected in [('fixed', 2.5), ('sine', 5), ('square', 5), ('triangle', 5)]:
            profile = Profile(0.25, 0.75, mode, 10)
            self.assertAlmostEqual(profile.integral(10), expected)
            self.assertGreater(profile.integral(20), profile.integral(17))

    def test_collisions_are_rejected_with_the_point_number(self):
        point = dict(table='IR', address=100, metric='voltage_l1')
        with self.assertRaisesRegex(ValueError, 'point 2'):
            Meter.parse(dict(name='CTA', unit_id=1, points=[point, dict(point, address=101)]), None)


class TcpTests(unittest.IsolatedAsyncioTestCase):
    async def open_device(self, devices):
        server = ModbusTcpServer([*devices, unavailable_device()], address=('127.0.0.1', 0))
        await server.serve_forever(background=True)
        self.addAsyncCleanup(server.shutdown)
        port = server.transport.sockets[0].getsockname()[1]
        client = AsyncModbusTcpClient('127.0.0.1', port=port, timeout=1)
        self.assertTrue(await client.connect())
        self.addCleanup(client.close)
        return client

    async def test_meters_read_coherent_snapshots_and_separate_units(self):
        self.elapsed = 3
        meters = load_meters(Path(__file__).with_name('meters.demo.json'))
        client = await self.open_device([meter_device(meter, 0, lambda: self.elapsed) for meter in meters])

        async def sample(unit):
            response = await client.read_input_registers(100, count=26, device_id=unit)
            self.assertFalse(response.isError(), response)
            words = response.registers
            return [decode(words[i:i+2], 'f') for i in range(0, 22, 2)] + [decode(words[22:], 'd')]

        first = await sample(10)
        other = await sample(11)
        self.assertNotEqual(first, other)
        self.elapsed = 11
        later = await sample(10)
        self.assertGreater(later[8], first[8])
        self.assertGreater(later[11], first[11])
        self.assertAlmostEqual(sum(v * i for v, i in zip(later[:3], later[3:6])) * later[7] / 1000, later[8], places=5)
        self.assertAlmostEqual(math.hypot(later[8], later[9]), later[10], places=5)
        self.assertEqual(later[11], (await sample(10))[11])
        self.assertTrue((await client.read_input_registers(126, device_id=10)).isError())
        unknown = await client.read_input_registers(100, device_id=99)
        self.assertEqual(unknown.exception_code, ExcCodes.GATEWAY_NO_RESPONSE)

    async def test_configured_holding_registers_and_legacy_writes(self):
        meter = Meter.parse(dict(unit_id=20, name='Essai', points=[
            dict(table='HR', address=40, format='INT16', profile=dict(mode='fixed', range=[-12, 0])),
        ]), None)
        client = await self.open_device([meter_device(meter, 0, lambda: 0), atelier_device(1, False, 0)])
        self.assertEqual((await client.read_holding_registers(40, device_id=20)).registers, [0xFFF4])
        self.assertTrue((await client.write_register(40, 100, device_id=20)).isError())
        self.assertEqual((await client.read_holding_registers(0, count=2)).registers, [0x1234, 0x3412])
        self.assertEqual((await client.read_input_registers(0)).registers, [0x1234])
        self.assertFalse((await client.write_registers(30, [0x1234, 0xABCD])).isError())
        self.assertEqual((await client.read_holding_registers(30, count=2)).registers, [0x1234, 0xABCD])
        self.assertFalse((await client.write_coils(0, [True, False, True])).isError())
        self.assertEqual((await client.read_coils(0, count=3)).bits[:3], [True, False, True])
        self.assertEqual((await client.read_discrete_inputs(0, count=3)).bits[:3], [True, False, True])


if __name__ == '__main__':
    unittest.main()
