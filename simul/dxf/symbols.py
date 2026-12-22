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

"""Bibliothèque de blocs du centre hospitalier, dessinée à l'échelle 1:1."""

from math import cos, sin, tau

from drawing import block


def joinery(doc):
    for cm in (90, 110, 140):
        p = block(doc, f"PORTE-{cm}")
        w = cm/100
        p.box(0, 0, .045, w)
        p.arc(0, 0, w, 0, 90)
        for x in (-.06, w):
            p.box(x, -.09, .06, .18)
        p.line(-.05, w-.12, .10, w-.12)
        p.circle(.06, w-.12, .025)

    for cm in (210, 300, 360):
        p = block(doc, f"BAIE-{cm}")
        w = cm/100
        p.box(0, -.12, w, .24)
        for j in range(3):
            x = j*w/3
            p.box(x, -.07, .065, .14)
            p.box(x+.065, -.025, w/3-.065, .05)
            p.line(x+.065, 0, x+w/3, 0)
        p.box(w-.065, -.07, .065, .14)
        for i in range(4):
            p.put(f"MONTANT-{(210, 300, 360).index(cm)}", w*i/3, 0)

    p = block(doc, "ESCALIER-U")
    p.path([(1, 0), (0, 0), (0, 7.6), (1, 7.6)])
    p.path([(2.6, 0), (3.6, 0), (3.6, 7.6), (2.6, 7.6)])
    p.put("PORTE-140", 1.1, 0)
    p.put("PORTE-140", 2.5, 7.6, 180)
    for x in (.12, 1.94):
        for j in range(16):
            p.line(x, 1.55+j*.30, x+1.54, 1.55+j*.30)
        for offset in (.08, 1.46):
            p.box(x+offset, 1.4, .04, 4.8)
    p.path([(.9, .8), (.9, 6.8), (2.7, 6.8), (2.7, .8)])
    p.path([(2.45, 1.2), (2.7, .8), (2.95, 1.2)])

    p = block(doc, "MONTE-LIT")
    p.path([(1, 0), (0, 0), (0, 4), (3.4, 4), (3.4, 0), (2.4, 0)])
    p.box(.25, .25, 2.9, 3.35)
    p.line(.25, .25, 3.15, 3.6)
    p.line(3.15, .25, .25, 3.6)
    for y in (.05, .13):
        p.box(.8, y, 1.8, .06)


def furniture(doc):
    p = block(doc, "SIEGE")
    p.box(0, 0, .54, .52)
    p.box(.055, .04, .43, .38)
    p.box(.03, .44, .48, .065)
    for x in (.015, .475):
        p.box(x, .12, .05, .31)
        for y in (.06, .45):
            p.circle(x+.025, y, .018)

    p = block(doc, "LIT-MEDICAL")
    p.box(0, 0, 1.02, 2.18)
    p.box(.065, .09, .89, 2)
    p.box(.16, 1.63, .70, .38)
    p.box(.19, 1.66, .64, .32)
    p.line(.07, 1.47, .95, 1.47)
    p.line(.07, 1.37, .95, 1.37)
    for y in (.02, 2.11):
        p.box(-.04, y, 1.1, .05)
    for x in (.02, .98):
        for y in (.25, 1.15):
            p.box(x-.04, y, .08, .73)
            for i in range(6):
                p.line(x-.04, y+.08+.11*i, x+.04, y+.08+.11*i)
        for y in (.12, 2.04):
            p.circle(x, y, .06)
            p.circle(x, y, .025)

    p = block(doc, "POSTE-INFO")
    p.box(0, 0, 1.6, .8)
    p.box(.48, .1, .64, .06)
    p.box(.69, .16, .22, .09)
    p.box(.53, .42, .48, .17)
    for i in range(1, 12):
        p.line(.53+.04*i, .42, .53+.04*i, .59)
    for i in range(1, 4):
        p.line(.53, .42+.04*i, 1.01, .42+.04*i)
    p.circle(1.13, .5, .04)
    p.put("SIEGE", .54, .87)

    p = block(doc, "CASIER")
    p.box(0, 0, .6, .6)
    p.box(.03, .03, .54, .54)
    p.line(.05, .55, .55, .05)
    p.line(.05, .05, .55, .55)
    p.box(.23, .55, .14, .03)

    p = block(doc, "LAVABO")
    p.box(0, 0, .65, .5)
    p.box(.055, .1, .54, .35)
    p.circle(.325, .22, .03)
    p.circle(.325, .06, .025)
    p.box(.31, .06, .03, .11)

    p = block(doc, "SALLE-EAU")
    p.path([(0, 0), (0, .25), (.1, .25), (.1, 0)])
    p.box(0, 1.25, .1, 1.35)
    p.box(.1, 2.5, 2.1, .1)
    p.line(-.04, 1.25, -.04, 2.35)
    p.box(1.1, 1.4, 1.1, 1.1)
    for x in (1.1, 2.2):
        for y in (1.4, 2.5):
            p.line(x, y, 1.65, 1.95)
    p.circle(1.65, 1.95, .06)
    p.put("LAVABO", .34, .12)
    p.box(2, .38, .2, .48)
    p.arc(1.64, .62, .2, 90, 270)
    p.arc(1.64, .62, .14, 90, 270)
    for y in (.42, .82):
        p.line(1.64, y, 2, y)
    p.line(1.32, 1.06, 2.1, 1.06)

    p = block(doc, "SCANNER")
    p.box(0, 0, 3.2, 1.15)
    for r in (.38, .46, .54):
        p.circle(1.6, .575, r)
    p.box(1.18, 1.15, .84, 2.65)
    p.box(1.25, 1.2, .7, 2.45)
    p.box(.12, .18, .45, .68)

    p = block(doc, "SCIALYTIQUE")
    for r in (.42, .36, .12):
        p.circle(0, 0, r)
    for i in range(8):
        p.circle(.245*cos(i*tau/8), .245*sin(i*tau/8), .075)


def services(doc):
    for cm in (30, 45, 60):
        p = block(doc, f"DIFFUSEUR-{cm}")
        for i in range(5):
            r = cm/200*(1-i*.17)
            p.box(-r, -r, 2*r, 2*r)
        p.line(-r, -r, r, r)
        p.line(-r, r, r, -r)
    p = block(doc, "DALLE-LED")
    p.box(-.3, -.3, .6, .6)
    p.line(-.3, -.3, .3, .3)
    p.line(.3, -.3, -.3, .3)
    p = block(doc, "DETECTEUR")
    p.circle(0, 0, .09)
    p.circle(0, 0, .06)
    p.line(-.12, 0, .12, 0)
    p.line(0, -.12, 0, .12)
    p = block(doc, "POUTRE-CLIMATIQUE")
    p.box(0, 0, 2.4, .42)
    for i in range(24):
        p.line(.05+.1*i, .04, .05+.1*i, .38)
    p.box(.03, .04, 2.34, .34)
    p = block(doc, "ARMOIRE-ELEC")
    p.box(0, 0, .8, .6)
    for i in range(3):
        p.box(.08, .06+.15*i, .64, .12)
        for j in range(8):
            p.box(.1+j*.075, .085+.15*i, .055, .07)
