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

"""Abords paysagers, repérage des axes et habillage du plan."""

from math import cos, sin, tau

from drawing import Pen, block
from hospital import HALF


def landscape(doc):
    for i in range(5):
        tree = block(doc, f"ARBRE-{i}")
        tree.circle(0, 0, .18)
        crown = []
        for j in range(48):
            a = tau*j/48
            r = 1.65+.14*i+.23*sin(9*a+i)+.18*cos(5*a)
            crown.append((r*cos(a), r*sin(a)))
            if j % 4 == 0:
                tree.line(.18*cos(a), .18*sin(a), r*.64*cos(a+.16), r*.64*sin(a+.16))
        tree.path(crown, True)

    p = Pen(doc.modelspace(), "CHEMINS")
    for x in (42, 126, 210):
        for sign in (-1, 1):
            if x == 126 and sign < 0:
                continue
            # Allée centrale, chemin de promenade et deux rangées de plantations.
            for side in (-1, 1):
                p.line(x+side*1.6, sign*HALF, x+side*1.6, sign*106)
                for j in range(10):
                    u = x+side*(11+3*sin(j))
                    v = sign*(25+8*j)
                    p.on("VEGETATION").put(f"ARBRE-{j%5}", u, v, j*23)
                    if j % 3 == 0:
                        p.on("PARVIS").box(x+side*3-1, v, 2, .5)
            for y in (46, 76, 106):
                for offset in (-1, 1):
                    p.line(x-20, sign*y+offset, x+20, sign*y+offset)
            p.on("SIGNAL").label(f"JARDIN {int(x//84)+1}{'N' if sign > 0 else 'S'}",
                                 x, sign*112, .68)

    # Parvis sud, boucle de dépose et marquise dans l'axe du hall.
    p = p.on("PARVIS")
    for r in (8, 14):
        p.arc(126, -49, r, 0, 180)
        for side in (-1, 1):
            p.line(126+side*r, -49, 126+side*r, -145)
    for i in range(16):
        p.box(121.5+.6*i, -39.8, .28, 4.2)
    for i in range(8):
        p.on("VEGETATION").put(f"ARBRE-{i%5}", 126, -58-i*10)
    p.on("VERRIERE").box(115, -29, 22, 12.2)
    for i in range(11):
        p.on("VERRIERE").line(116+i*2, -29, 116+i*2, -HALF)
    p.on("SIGNAL").label("ENTREE PRINCIPALE", 126, -32, .85)
    p.on("SIGNAL").label("DEPOSE MINUTE", 126, -52, .66)


def sheet(doc, revision):
    """Les extrémités de cote et le cartouche ne bougent pas lors du réimport."""
    p = Pen(doc.modelspace(), "AXES")
    for i in range(35):
        x = -HALF+i*8.4
        for sign in (-1, 1):
            p.circle(x, sign*171, 1.1)
            p.label(str(i+1), x, sign*171, .72)
        if i < 34:
            p.dimension(x, x+8.4, 167)
    p.dimension(-HALF, 252+HALF, 175)
    for i in range(39):
        y = (i-19)*8.4
        for x in (-26, 278):
            p.circle(x, y, 1.1)
            p.label(f"Y{i+1}", x, y, .54)
    p = p.on("CARTOUCHE")
    p.box(-32, -194, 316, 376)
    p.box(-31, -193, 314, 374)
    # Règles graduées tous les 50 cm, divisions principales de 5 m.
    # Les quatre rives sont ainsi représentées dans l'échantillon du cadrage
    # automatique, même lorsque le mobilier est beaucoup plus dense que le cadre.
    for sign in (-1, 1):
        for i in range(-315, 316):
            y = -6+188*sign
            p.line(126+i/2, y, 126+i/2, y-sign*(.85 if i % 10 == 0 else .35))
        for i in range(-375, 376):
            x = 126+158*sign
            p.line(x, -6+i/2, x-sign*(.85 if i % 10 == 0 else .35), -6+i/2)
    p.line(-31, -176, 283, -176)
    for x in (53, 161, 236, 265):
        p.line(x, -193, x, -176)
    p.label("CENTRE HOSPITALIER  /  IS-DEMO-CH-01", 11, -182, 2.1)
    p.label("PROJET FICTIF    -    INSTANTSERVICE", 11, -188, 1.12)
    p.label("NIVEAU 00    /    PLAN D'ENSEMBLE", 107, -182, 2.35)
    p.label("ARCHITECTURE   +   LOTS TECHNIQUES    /    UNITE : METRE", 107, -188, 1.1)
    p.label("PREMIERE EMISSION" if revision == "A" else "EXTENSION D   /   REAMENAGEMENT E",
            198, -182, 1.54)
    p.label("DOCUMENT DE SIMULATION   -   NON EXECUTABLE", 198, -188, 1.06)
    p.label("INDICE", 250, -180, 1.24)
    p.label(revision, 250, -187, 4.1)
    p.label("N", 274, -179, 1.6)
    p.path([(274, -181), (271, -190), (274, -188), (277, -190)], True)
    p.line(274, -181, 274, -188)
    for i in range(5):
        p.box(28+i*5, -158, 5, 1, i % 2 == 0)
    p.label("0            10             20 m", 39, -161, 1.1)
