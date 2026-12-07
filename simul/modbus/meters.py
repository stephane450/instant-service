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
"""Configuration des points et calcul des mesures des centrales simulées."""

import json
import math
import struct
from dataclasses import dataclass

FORMATS = {
    "UINT16": "H", "INT16": "h", "UINT32": "I", "INT32": "i",
    "FLOAT32": "f", "FLOAT64": "d",
}
ORDERS = ("BE", "LE", "BE_SWAP", "LE_SWAP")
METRICS = (
    "voltage_l1", "voltage_l2", "voltage_l3",
    "current_l1", "current_l2", "current_l3",
    "frequency", "power_factor", "active_power", "reactive_power",
    "apparent_power", "active_energy",
)


def number(value, name):
    if type(value) not in (int, float) or not -1e100 <= value <= 1e100:
        raise ValueError(f"{name} doit être un nombre fini")
    return float(value)


def integer(value, name, minimum, maximum):
    if type(value) is not int or not minimum <= value <= maximum:
        raise ValueError(f"{name} doit être un entier entre {minimum} et {maximum}")
    return value


def bounds(values, name):
    if not isinstance(values, list) or len(values) != 2:
        raise ValueError(f"{name} doit contenir deux bornes")
    lower, upper = (number(value, name) for value in values)
    if upper < lower:
        raise ValueError(f"les bornes de {name} sont inversées")
    return lower, upper


@dataclass(frozen=True)
class Profile:
    minimum: float
    maximum: float
    mode: str
    period: float

    @classmethod
    def parse(cls, raw):
        if not isinstance(raw, dict):
            raise ValueError("un profil doit être un objet")
        lower, upper = bounds(raw.get("range"), "range")
        mode = raw.get("mode")
        if mode not in ("fixed", "sine", "triangle", "square"):
            raise ValueError("mode attendu parmi fixed, sine, triangle et square")
        period = number(raw.get("period_seconds", 1 if mode == "fixed" else None), "period_seconds")
        if period <= 0:
            raise ValueError("period_seconds doit être positif")
        return cls(lower, upper, mode, period)

    def at(self, elapsed):
        phase = (elapsed % self.period) / self.period
        if self.mode == "fixed":
            return self.minimum
        if self.mode == "square":
            return self.minimum if phase < 0.5 else self.maximum
        if self.mode == "triangle":
            fraction = 1 - abs(2 * phase - 1)
        else:
            fraction = (1 - math.cos(math.tau * phase)) / 2
        return self.minimum + (self.maximum - self.minimum) * fraction

    def integral(self, elapsed):
        """Intègre la charge sans dépendre du nombre de lectures Modbus."""
        if self.mode == "fixed":
            return elapsed * self.minimum
        cycles, remainder = divmod(elapsed, self.period)
        phase = remainder / self.period
        if self.mode == "square":
            partial = max(phase - 0.5, 0)
        elif self.mode == "triangle":
            partial = phase ** 2 if phase <= 0.5 else 0.5 - (1 - phase) ** 2
        else:
            partial = (phase - math.sin(math.tau * phase) / math.tau) / 2
        return elapsed * self.minimum + (self.maximum - self.minimum) * self.period * (cycles / 2 + partial)


@dataclass(frozen=True)
class Point:
    table: str
    address: int
    format: str
    order: str
    metric: str | None
    profile: Profile | None

    @property
    def width(self):
        return struct.calcsize('>' + FORMATS[self.format]) // 2

    def encode(self, value):
        code = FORMATS[self.format]
        encoded = struct.pack('>' + code, value if code in ('f', 'd') else round(value))
        words = [encoded[index:index + 2] for index in range(0, len(encoded), 2)]
        if self.order.startswith('LE'):
            words.reverse()
        if self.order.endswith('_SWAP'):
            words = [word[::-1] for word in words]
        return [int.from_bytes(word, 'big') for word in words]

    @classmethod
    def parse(cls, raw):
        if not isinstance(raw, dict):
            raise ValueError("un point doit être un objet")
        table, format, order = raw.get("table", "IR"), raw.get("format", "FLOAT32"), raw.get("order", "BE")
        if table not in ("IR", "HR") or format not in tuple(FORMATS) or order not in ORDERS:
            raise ValueError("table, format ou ordre de registres inconnu")
        metric = raw.get("metric")
        profile = Profile.parse(raw["profile"]) if "profile" in raw else None
        if (metric is None) == (profile is None) or (metric is not None and metric not in METRICS):
            raise ValueError("renseigner une mesure connue ou un profil indépendant")
        point = cls(table, integer(raw.get("address"), "address", 0, 65535), format, order, metric, profile)
        if point.address + point.width > 65536:
            raise ValueError("le point dépasse la table de registres")
        if profile:
            try:
                point.encode(profile.minimum)
                point.encode(profile.maximum)
            except (OverflowError, struct.error) as error:
                raise ValueError("bornes incompatibles avec le format du point") from error
        return point


def parse_points(raw):
    if not isinstance(raw, list) or not raw:
        raise ValueError("points doit être une liste non vide")
    points = []
    occupied = set()
    for index, row in enumerate(raw, 1):
        try:
            point = Point.parse(row)
            locations = {(point.table, address) for address in range(point.address, point.address + point.width)}
            if occupied & locations:
                raise ValueError("registres déjà utilisés dans cette table")
            occupied.update(locations)
            points.append(point)
        except ValueError as error:
            raise ValueError(f"point {index} : {error}") from error
    return points


@dataclass(frozen=True)
class Meter:
    name: str
    unit_id: int
    points: list[Point]
    load: Profile | None
    rated_kw: float = 0
    nominal_voltage: float = 230
    nominal_frequency: float = 50
    power_factor_range: tuple[float, float] = (0.85, 0.98)
    initial_kwh: float = 0

    @classmethod
    def parse(cls, raw, shared_points):
        if not isinstance(raw, dict):
            raise ValueError("une centrale doit être un objet")
        unit_id = integer(raw.get("unit_id"), "unit_id", 1, 247)
        name = raw.get("name")
        if not isinstance(name, str) or not name.strip():
            raise ValueError("nom de centrale manquant")
        points = parse_points(raw.get("points", shared_points))
        if not any(point.metric for point in points):
            return cls(name, unit_id, points, None)
        load = Profile.parse(raw.get("load"))
        rated = number(raw.get("rated_kw"), "rated_kw")
        voltage = number(raw.get("nominal_voltage", 230), "nominal_voltage")
        frequency = number(raw.get("nominal_frequency", 50), "nominal_frequency")
        power_factor = bounds(raw.get("power_factor", [0.85, 0.98]), "power_factor")
        energy = number(raw.get("initial_kwh", 0), "initial_kwh")
        if not (0 <= load.minimum <= load.maximum <= 1 and rated > 0 and voltage > 0 and frequency > 0
                and 0 < power_factor[0] <= power_factor[1] <= 1 and energy >= 0):
            raise ValueError("charge, puissance, tension, fréquence, facteur de puissance ou énergie hors limites")
        return cls(name, unit_id, points, load, rated, voltage, frequency, power_factor, energy)

    def measures(self, elapsed):
        if self.load is None:
            return {}
        load = self.load.at(elapsed)
        factor_min, factor_max = self.power_factor_range
        factor = factor_min + (factor_max - factor_min) * load
        voltage = [self.nominal_voltage * (1 - 0.018 * load + offset) for offset in (0.003, -0.004, 0.001)]
        active = self.rated_kw * load
        current = [active * 1000 * share / (phase * factor) for phase, share in zip(voltage, (0.34, 0.33, 0.33))]
        apparent = active / factor
        reactive = apparent * math.sqrt(1 - factor ** 2)
        energy = self.initial_kwh + self.rated_kw * self.load.integral(elapsed) / 3600
        frequency = self.nominal_frequency * (1 - 0.001 * load)
        return dict(zip(METRICS, [*voltage, *current, frequency, factor, active, reactive, apparent, energy]))


def load_meters(path):
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict) or not isinstance(data.get("devices"), list) or not data["devices"]:
        raise ValueError("le fichier doit contenir une liste devices non vide")
    meters = []
    units = set()
    for index, raw in enumerate(data["devices"], 1):
        try:
            meter = Meter.parse(raw, data.get("points"))
            if meter.unit_id in units:
                raise ValueError(f"unit_id {meter.unit_id} en double")
            units.add(meter.unit_id)
            meters.append(meter)
        except ValueError as error:
            raise ValueError(f"centrale {index} : {error}") from error
    return meters
