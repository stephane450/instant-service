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

"""Génération indépendante des deux révisions de l'hôpital fictif IS-DEMO-CH-01."""

import argparse
from pathlib import Path

import ezdxf
from ezdxf import units

import details
import hospital
import rooms
import site_plan
import symbols


def create(revision):
    if revision not in ("A", "B"):
        raise ValueError("Indice attendu : A ou B")
    doc = ezdxf.new("R2010", units=units.M)
    details.facade(doc)
    details.equipment(doc)
    details.ceiling(doc)
    symbols.joinery(doc)
    symbols.furniture(doc)
    symbols.services(doc)
    rooms.assemblies(doc)
    hospital.build(doc, revision)
    site_plan.landscape(doc)
    site_plan.sheet(doc, revision)
    doc.set_modelspace_vport(height=395, center=(126, -6))
    return doc


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=Path(__file__).parent / "out",
                        help="dossier de destination des DXF ASCII")
    parser.add_argument("--revision", choices=("A", "B", "AB"), default="AB")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    # Figer les dates et identifiants ajoutés par ezdxf pour les tests de comparaison.
    ezdxf.options.write_fixed_meta_data_for_testing = True
    for revision in args.revision:
        doc = create(revision)
        audit = doc.audit()
        if audit.has_errors:
            audit.print_error_report()
            raise RuntimeError("Échec du contrôle DXF")
        path = args.out / f"IS-DEMO-CH-01-N00-{revision}.dxf"
        doc.saveas(path, fmt="asc")
        print(f"{path} : {len(doc.layers)} calques, {len(doc.blocks)-2} blocs, "
              f"{len(doc.modelspace())} entités avant dépliage")


if __name__ == "__main__":
    main()
