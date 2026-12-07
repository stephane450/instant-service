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

"""Charge les points BACnet simples et fait évoluer leurs mesures."""

import asyncio
import json
import math
from dataclasses import dataclass

from bacpypes3.basetypes import EngineeringUnits
from bacpypes3.local.analog import AnalogInputObject
from bacpypes3.local.binary import BinaryValueObject
from bacpypes3.local.multistate import MultiStateValueObject


@dataclass(frozen=True)
class Point:
    kind: str
    instance: int
    name: str
    minimum: float
    maximum: float
    mode: str
    period: float
    units: str | None

    def value_at(self, elapsed):
        """Calcule la mesure depuis une horloge monotone pour garder un cycle reproductible."""
        phase = (elapsed % self.period) / self.period
        if self.mode == "fixed":
            return self.minimum
        if self.mode == "square":
            return self.minimum if phase < 0.5 else self.maximum
        if self.mode == "triangle":
            fraction = 1 - abs(2 * phase - 1)
        else:
            fraction = (1 - math.cos(math.tau * phase)) / 2
        value = self.minimum + (self.maximum - self.minimum) * fraction
        return value if self.kind == "analog-input" else round(value)

    def bacnet_value(self, elapsed):
        value = self.value_at(elapsed)
        if self.kind == "binary-value":
            return "active" if value else "inactive"
        return value

    def make_object(self):
        properties = dict(
            objectIdentifier=(self.kind, self.instance),
            objectName=self.name,
            presentValue=self.bacnet_value(0),
            outOfService=False,
        )
        if self.kind == "analog-input":
            return AnalogInputObject(**properties, units=self.units)
        if self.kind == "binary-value":
            return BinaryValueObject(**properties)
        return MultiStateValueObject(**properties, numberOfStates=self.maximum)


def finite_number(value):
    return type(value) in (int, float) and -3.4e38 <= value <= 3.4e38


def parse_point(row):
    if not isinstance(row, dict):
        raise ValueError("un point doit être un objet JSON")
    kind = row.get("type")
    instance = row.get("instance")
    name = row.get("name")
    limits = row.get("range")
    mode = row.get("mode")
    period = row.get("period_seconds", 1 if mode == "fixed" else None)
    if kind not in ("analog-input", "binary-value", "multi-state-value"):
        raise ValueError("type BACnet inconnu")
    if type(instance) is not int or not 0 <= instance < 4_194_303:
        raise ValueError("instance BACnet hors limites")
    if not isinstance(name, str) or not name.strip():
        raise ValueError("nom de point manquant")
    if not isinstance(limits, list) or len(limits) != 2 or not all(map(finite_number, limits)):
        raise ValueError("range doit contenir deux nombres finis")
    minimum, maximum = limits
    if minimum > maximum:
        raise ValueError("les bornes de range doivent être croissantes")
    if mode not in ("fixed", "sine", "triangle", "square"):
        raise ValueError("mode attendu parmi fixed, sine, triangle et square")
    if not finite_number(period) or period <= 0:
        raise ValueError("period_seconds doit être strictement positif")
    if kind == "binary-value" and (mode not in ("fixed", "square") or any(
        type(value) is not int or value not in (0, 1) for value in limits
    )):
        raise ValueError("un binaire utilise les bornes entières 0 ou 1 et le mode fixed ou square")
    if kind == "multi-state-value" and any(
        type(value) is not int or not 1 <= value <= 4_294_967_295 for value in limits
    ):
        raise ValueError("les états multiples sont des entiers strictement positifs sur 32 bits")
    units = row.get("units", "no-units") if kind == "analog-input" else None
    if kind == "analog-input":
        if not isinstance(units, str):
            raise ValueError("units doit être un nom d'unité BACnet")
        try:
            EngineeringUnits(units)
        except (TypeError, ValueError, KeyError) as error:
            raise ValueError(f"unité BACnet inconnue : {units}") from error
    return Point(kind, instance, name.strip(), minimum, maximum, mode, period, units)


def load_points(path):
    document = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(document, dict) or not isinstance(document.get("points"), list):
        raise ValueError("le fichier doit contenir une liste points")
    points = []
    identifiers = set()
    names = set()
    for index, row in enumerate(document["points"], 1):
        try:
            point = parse_point(row)
            identifier = (point.kind, point.instance)
            if identifier in identifiers or point.name in names:
                raise ValueError("identifiant BACnet ou nom en double")
            identifiers.add(identifier)
            names.add(point.name)
            points.append(point)
        except ValueError as error:
            raise ValueError(f"point {index} : {error}") from error
    return points


def install_points(app, points):
    """Enregistre les mesures en préservant les objets fixes du simulateur."""
    objects = []
    for point in points:
        try:
            obj = point.make_object()
            app.add_object(obj)
        except (TypeError, ValueError, KeyError, RuntimeError) as error:
            raise ValueError(f"{point.kind}:{point.instance} ({point.name}) : {error}") from error
        if point.mode != "fixed":
            objects.append((point, obj))
    return objects


async def update_points(objects):
    if not objects:
        await asyncio.Event().wait()
        return
    clock = asyncio.get_running_loop().time
    start = clock()
    while True:
        elapsed = clock() - start
        for point, obj in objects:
            obj.presentValue = point.bacnet_value(elapsed)
        await asyncio.sleep(0.5)
