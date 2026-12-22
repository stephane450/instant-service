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

"""Détails constructifs utilisés à fort grossissement et en vue technique."""

from drawing import block


def facade(doc):
    # Brise-soleil des baies : lames perpendiculaires au vitrage, sur deux rails.
    # Les réservations centrales correspondent aux montants des trois ouvrants.
    for cm in (210, 300, 360):
        width = cm/100
        p = block(doc, f"BSO-{cm}")
        for y in (.28, .54):
            p.box(0, y, width, .025)
        for j in range(4):
            p.box(j*width/3-.024, .12, .048, .46)
        for i in range(cm//15):
            p.box(.065+i*.15, .235, .02, .38)
        p = block(doc, f"CONVECTEUR-{cm}")
        p.box(0, -.49, width, .23)
        for j in range(1, cm//6):
            x = j*.06
            p.line(x, -.465, x, -.285)
        for x in (.025, width-.025):
            p.circle(x, -.375, .018)
        for y in (-.465, -.285):
            p.line(.05, y, width-.05, y)

    # Les meneaux et traverses restent solidaires de la baie quand on masque
    # les protections solaires ou le lot chauffage.
    for profile, width in enumerate((.042, .058, .07)):
        p = block(doc, f"MONTANT-{profile}")
        for y in (-.11, .04):
            p.box(-width/2, y, width, .07)
            p.box(-width/2+.006, y+.006, width-.012, .058)
        for side in (-1, 1):
            p.line(side*.011, -.04, side*.011, .04)
            for y in (-.035, .035):
                p.box(side*width/2-.012, y-.009, .024, .018)


def equipment(doc):
    # La protection de paroi est découpée aux portes. Les attaches sont placées
    # sur le côté circulation, contrairement aux équipements de la pièce.
    for cm in (90, 110, 140):
        for n in (1, 2):
            p = block(doc, f"MAIN-COURANTE-{cm}-{n}")
            a, b = .35+cm/100+.2, n*4.2-.15
            p.box(a, -.24, b-a, .05)
            for j in range(4*n):
                x = a+.06+j*(b-a-.12)/(4*n-1)
                p.box(x-.025, -.19, .05, .07)
                p.circle(x, -.155, .012)

    for size in (2, 3, 4):
        p = block(doc, f"BANDEAU-{size}")
        p.box(0, 0, .12, size*.64)
        for j in range(size):
            for i in range(4):
                y = .11+i*.14+j*.64
                p.box(.01, y-.05, .10, .10)
                p.circle(.06, y, .036)
                for dy in (-.012, .012):
                    p.circle(.06, y+dy, .005)
    for count in (2, 3, 4, 5):
        p = block(doc, f"CHARIOT-{count}")
        p.box(0, 0, .68, .47)
        p.box(.04, .04, .6, .39)
        for j in range(count):
            p.box(.05+.58*j/count, .06, .58/count-.01, .35)
        for x in (.04, .64):
            p.circle(x, .05, .035)
            p.circle(x, .42, .035)
        p.box(.68, .06, .065, .35)


def ceiling(doc):
    # Calepinage des dalles démontables, joint creux de 15 mm.
    p = block(doc, "RANG-PLAFOND")
    for j in range(7):
        p.box(j*.6+.015, .015, .57, .57)
    for cm in (30, 45, 60):
        p = block(doc, f"REGISTRE-{cm}")
        w = cm/100
        p.box(-w/2, -.14, w, .28)
        p.line(-w/2, -.14, w/2, .14)
        p.line(w/2, -.14, -w/2, .14)
        for x in (-w/2, w/2):
            p.circle(x, 0, .035)
            p.line(x-.04, 0, x+.04, 0)
