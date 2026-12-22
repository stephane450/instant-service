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

"""Contrôles structurels des plans avant publication d'une démonstration."""

import io
import unittest

import ezdxf

from generate import create
from hospital import WINGS, length


class PlanTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.plans = {rev: create(rev) for rev in "AB"}

    def test_integrity(self):
        for doc in self.plans.values():
            self.assertFalse(doc.audit().has_errors)
            self.assertEqual(doc.units, ezdxf.units.M)
            self.assertGreaterEqual(len(doc.blocks)-2, 100)
            self.assertGreaterEqual(len(doc.layers), 150)
            space = doc.modelspace()
            self.assertGreaterEqual(len(space.query("TEXT")), 4000)
            for block in doc.blocks:
                for ref in block.query("INSERT"):
                    self.assertIn(ref.dxf.name, doc.blocks)
                    self.assertIn(ref.dxf.layer, doc.layers)

    def test_revisions(self):
        a, b = self.plans.values()
        layers = lambda doc: {item.dxf.name for item in doc.layers}
        self.assertEqual(layers(b)-layers(a), {"REV-B-EXTENSION", "REV-B-GTB-SONDES"})
        self.assertFalse(layers(a)-layers(b))
        self.assertEqual(length("D", 26, "B")-length("D", 26, "A"), 4)
        # Une recette doit pouvoir retrouver les mêmes équipements dans les
        # six ailes non concernées, indépendamment des identifiants internes DXF.
        for code, *_ in WINGS:
            def positions(doc):
                return [(e.dxf.name, tuple(e.dxf.insert), e.dxf.rotation)
                        for e in doc.modelspace().query("INSERT")
                        if e.dxf.layer.startswith(code+"-")]
            self.assertEqual(positions(a) == positions(b), code not in ("D", "E"))
        labels = lambda doc: {e.dxf.text for e in doc.modelspace().query("TEXT")}
        self.assertIn("E-E10", labels(a))
        self.assertNotIn("E-E10", labels(b))
        self.assertIn("GTB-CO2-E09", labels(b))

    def test_ascii_roundtrip(self):
        # Le lecteur Rust attend un fichier texte en espace objet.
        stream = io.StringIO()
        self.plans["A"].write(stream)
        stream.seek(0)
        restored = ezdxf.read(stream)
        self.assertEqual(len(restored.modelspace()), len(self.plans["A"].modelspace()))


if __name__ == "__main__":
    unittest.main()
