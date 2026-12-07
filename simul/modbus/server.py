#!/usr/bin/env python3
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
"""Simulateur Modbus TCP de centrales de mesure avec PyModbus."""

import argparse
import asyncio
import logging
from pathlib import Path
import struct
import time

from meters import Point, load_meters

try:
    from pymodbus.constants import ExcCodes
    from pymodbus.server import StartAsyncTcpServer
    from pymodbus.simulator import DataType, SimData, SimDevice
except ModuleNotFoundError as error:
    if error.name != "pymodbus":
        raise
    raise SystemExit("Installez PyModbus avec python -m pip install -r simul/modbus/requirements.txt.") from None


def meter_device(meter, started, clock=time.monotonic):
    tables = {table: [point for point in meter.points if point.table == table] for table in ("HR", "IR")}

    async def refresh(function, base, _address, _count, registers, incoming):
        table = {3: "HR", 4: "IR"}.get(function)
        if incoming is not None or not tables.get(table):
            return ExcCodes.ILLEGAL_ADDRESS
        # Un relevé groupé utilise le même instant pour tous les registres de la centrale.
        elapsed = int((clock() - started) * 2) / 2
        measures = meter.measures(elapsed)
        try:
            encoded = [
                (point.address - base, point.encode(point.profile.at(elapsed) if point.profile else measures[point.metric]))
                for point in tables[table]
            ]
        except (OverflowError, struct.error):
            return ExcCodes.DEVICE_FAILURE
        for offset, words in encoded:
            registers[offset:offset + len(words)] = words
        return None

    def registers(table):
        return [SimData(point.address, count=point.width, datatype=DataType.REGISTERS, readonly=True)
                for point in tables[table]] or [SimData(0, datatype=DataType.REGISTERS, readonly=True)]

    # PyModbus attend quatre blocs, y compris pour les espaces absents de la centrale.
    def unused_bits():
        return [SimData(0, values=False, datatype=DataType.BITS)]

    return SimDevice(meter.unit_id, (unused_bits(), unused_bits(), registers("HR"), registers("IR")), action=refresh)


def atelier_device(unit, live, started):
    """Préserve les registres témoins et les écritures du simulateur historique."""
    holding = [0] * 1024
    holding[:4] = [0x1234, 0x3412, 42, -42]
    for index, order in enumerate(("BE", "LE", "BE_SWAP", "LE_SWAP")):
        words = Point("HR", 0, "FLOAT32", order, None, None).encode(123.456)
        holding[10 + 2 * index:12 + 2 * index] = words
    holding[20:22] = Point("HR", 0, "INT32", "BE", None, None).encode(-123456)
    holding[24:28] = Point("HR", 0, "FLOAT64", "BE", None, None).encode(12345.6789)

    def raw_registers(values):
        signed_words = [word - 65536 if word > 32767 else word for word in values]
        return [SimData(0, values=signed_words, datatype=DataType.REGISTERS)]

    async def refresh(function, _base, _address, _count, registers, incoming):
        if live and incoming is None:
            seconds = int(time.monotonic() - started)
            if function in (3, 4):
                registers[100] = seconds & 0xFFFF
            elif function == 1:
                registers[0] = (registers[0] & ~1) | (seconds % 2)
        return None

    return SimDevice(unit, (
        [SimData(0, count=1024, values=False, datatype=DataType.BITS)],
        [SimData(0, values=[index % 2 == 0 for index in range(1024)], datatype=DataType.BITS)],
        raw_registers(holding),
        raw_registers(holding[:4] + [0] * 1020),
    ), action=refresh if live else None)


def unavailable_device():
    # L'unité de repli PyModbus renvoie l'exception de passerelle sans exposer de données.
    async def reject(_function, _base, _address, _count, _registers, _incoming):
        return ExcCodes.GATEWAY_NO_RESPONSE

    return SimDevice(0, SimData(0, count=65536, datatype=DataType.REGISTERS), action=reject)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=1502)
    parser.add_argument("--config", type=Path, help="Fichier JSON des centrales et des points.")
    parser.add_argument("--unit", type=int, help="Utiliser le jeu de registres de l'atelier historique.")
    parser.add_argument("--live", action="store_true", help="Faire varier HR100, IR100 et CO0 en mode atelier.")
    parser.add_argument("--verbose", action="store_true")
    args = parser.parse_args()
    if not 1 <= args.port <= 65535 or (args.unit is not None and not 1 <= args.unit <= 247):
        parser.error("port attendu entre 1 et 65535, unit entre 1 et 247")
    if args.config is not None and (args.unit is not None or args.live):
        parser.error("--config et les options de l'atelier sont mutuellement exclusives")
    logging.basicConfig(level=logging.DEBUG if args.verbose else logging.INFO, format="%(levelname)s %(message)s")
    started = time.monotonic()
    try:
        if args.unit is not None or args.live:
            devices = [atelier_device(args.unit or 1, args.live, started)]
            logging.info("Atelier Modbus TCP sur %s:%s, unité %s", args.host, args.port, devices[0].id)
        else:
            config = args.config or Path(__file__).with_name("meters.demo.json")
            meters = load_meters(config)
            devices = [meter_device(meter, started) for meter in meters]
            logging.info("Modbus TCP sur %s:%s, centrales : %s", args.host, args.port,
                         ", ".join(f"{meter.unit_id} - {meter.name}" for meter in meters))
        asyncio.run(StartAsyncTcpServer([*devices, unavailable_device()], address=(args.host, args.port)))
    except KeyboardInterrupt:
        pass
    except (OSError, ValueError, RuntimeError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
