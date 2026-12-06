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

"""Automate BACnet/IP de test pour les plannings InstantService."""

import asyncio

try:
    import bacpypes3
except ModuleNotFoundError as error:
    if error.name != "bacpypes3":
        raise
    raise SystemExit("BACpypes3 est absent de ce Python. Lancez sh start.sh depuis simul/bacnet.") from None

from bacpypes3.app import Application
from bacpypes3.argparse import SimpleArgumentParser
from bacpypes3.basetypes import DailySchedule, DateRange, TimeValue
from bacpypes3.local.analog import AnalogInputObject
from bacpypes3.local.binary import BinaryValueObject
from bacpypes3.local.multistate import MultiStateValueObject
from bacpypes3.local.schedule import ScheduleObject
from bacpypes3.primitivedata import Date, Null, Time, Unsigned


class SimulatorSchedule(ScheduleObject):
    def eval(self, date, time):
        # BACpypes3 0.1.1 peut renvoyer une restitution enveloppée dans AnyAtomic.
        # Pour ces plannings hebdomadaires, elle restitue la valeur par défaut.
        result = super().eval(date, time)
        if result is None:
            return self.scheduleDefault, (24, 0, 0, 0)
        value, next_transition = result
        atom = value.get_value() if hasattr(value, "get_value") else value
        if isinstance(atom, Null):
            value = self.scheduleDefault
        return value, next_transition


def make_schedule(instance, name, transitions):
    """Crée un planning actif du lundi au vendredi avec une période ouverte."""
    days = [
        DailySchedule(
            daySchedule=[TimeValue(time=Time(time), value=Unsigned(state))
                         for time, state in transitions] if weekday < 5 else []
        )
        for weekday in range(7)
    ]
    open_date = Date((255, 255, 255, 255))
    return SimulatorSchedule(
        objectIdentifier=("schedule", instance),
        objectName=name,
        effectivePeriod=DateRange(startDate=open_date, endDate=open_date),
        presentValue=Unsigned(0),
        scheduleDefault=Unsigned(0),
        weeklySchedule=days,
        exceptionSchedule=[],
        listOfObjectPropertyReferences=[],
        priorityForWriting=16,
        outOfService=False,
    )


async def main():
    parser = SimpleArgumentParser(description=__doc__)
    parser.set_defaults(address="127.0.0.1/32:47808", name="Simulateur Planning")
    args = parser.parse_args()
    app = Application.from_args(args)
    try:
        # Ces objets servent au test d'interopérabilité existant du dépôt.
        app.add_object(AnalogInputObject(
            objectIdentifier=("analog-input", 1), objectName="Temperature",
            description="Température simulée", presentValue=21.5,
            units="degrees-celsius", outOfService=False,
        ))
        app.add_object(BinaryValueObject(
            objectIdentifier=("binary-value", 2), objectName="Ventilation",
            presentValue="active", outOfService=False,
        ))
        app.add_object(MultiStateValueObject(
            objectIdentifier=("multi-state-value", 3), objectName="Mode",
            presentValue=2, numberOfStates=2, outOfService=False,
        ))
        app.add_object(make_schedule(
            4, "Horaires de confort", [("08:00:00.00", 1), ("18:00:00.00", 0)],
        ))
        app.add_object(make_schedule(
            5, "Horaires au centième", [("08:00:15.25", 1), ("08:00:45.50", 0)],
        ))
        print(f"BACnet/IP {args.address} · Device {args.instance}", flush=True)
        print("schedule:4 · Horaires de confort", flush=True)
        print("schedule:5 · Horaires au centième (08:00:15.25 → 08:00:45.50)", flush=True)
        await asyncio.Event().wait()
    finally:
        app.close()


if __name__ == "__main__":
    try:
        asyncio.run(main())
    except KeyboardInterrupt:
        pass
