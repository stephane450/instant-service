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

"""Plan du niveau principal. Les axes et numéros de travées sont stables entre indices."""

from drawing import Frame, Pen, layer
from rooms import BAY, CORE, DEPTH, HALF, HALL, register, room

# Code, axe transversal, sens, travées, programme dominant, programme secondaire.
# Les lacunes de la barre centrale font 12 travées, soit 50,40 m par patio.
WINGS = (
    ("A", 0, 1, 30, "MEDECINE", "CHAMBRE", "ISOLEMENT"),
    ("B", 84, 1, 34, "MATERNITE", "MATERNITE", "CHAMBRE"),
    ("C", 168, 1, 32, "CHIRURGIE", "CHAMBRE", "ISOLEMENT"),
    ("D", 252, 1, 26, "PEDIATRIE", "CHAMBRE", "MATERNITE"),
    ("E", 0, -1, 28, "CONSULTATIONS", "CONSULTATION", "BUREAU"),
    ("F", 84, -1, 26, "MEDICO TECHNIQUE", "BLOC OP", "REVEIL"),
    ("G", 168, -1, 28, "EXPLORATIONS", "RADIO", "IRM"),
    ("H", 252, -1, 30, "BIOLOGIE", "LABORATOIRE", "BUREAU"),
)
SUPPORT = ("SOINS", "LINGE", "OFFICE", "PHARMACIE", "VESTIAIRE", "RESERVE", "ELEC")
LOTS = {"AXES": 8, "NOYAUX": 7, "SIGNAL": 154, "POTEAUX": 250, "COTATIONS": 8,
        "PARVIS": 8, "VEGETATION": 94, "CHEMINS": 9, "CARTOUCHE": 7, "VERRIERE": 152}


def length(code, bays, revision):
    # Prolongement de la seule aile D, en deçà de la façade nord de B.
    return bays + (4 if revision == "B" and code == "D" else 0)


def program(code, main, second, i, count, revision, side):
    # Les pièces doubles sont calées sur la trame des poteaux (8,40 m).
    if i % 2:
        return main, 1
    if code == "E" and side == 1 and revision == "B" and i in (8, 10):
        return ("FORMATION" if i == 8 else "ATTENTE"), 2
    if i == 0:
        return ("SALLE FAMILLES" if code < "E" else "ATTENTE"), 2
    if i == count-2:
        return "REUNION", 2
    use = second if i % 8 == 6 else main
    return use, 2 if use in ("BLOC OP", "REVEIL", "IRM", "RADIO", "LABORATOIRE") else 1


def wing_plan(space, spec, revision):
    code, axis, sign, bays, title, main, second = spec
    register(space.doc, code)
    count = length(code, bays, revision)
    start = sign*HALF
    end = count*BAY
    p = Pen(space, "NOYAUX", Frame(axis, start, 90, sign, -1))
    p.on("SIGNAL").label(f"{code}   /   {title}", -2.1, 0, .74)
    p.on("SIGNAL").label(f"CTA-{code}01", -.75, 0, .36)
    p.on(code+"-MURS").box(end, -HALF, .28, 2*HALF, True)
    for first, last in ((0, count//2), (count//2+1, count-3)):
        p.on(code+"-MURS").box(first*BAY, -.09, (last-first)*BAY, .18)
    for side, letter in ((-1, "O"), (1, "E")):
        def local(i, offset, inward=False):
            return Pen(space, "NOYAUX", Frame(axis+side*offset, start+sign*i*BAY,
                                             90, sign, side if inward else -side))

        i = 0
        while i < count:
            use, n = program(code, main, second, i, count, revision, side)
            room(local(i, CORE+HALL), code, f"{code}-{letter}{i+1:02}", use, n, DEPTH)
            i += n

        # Deux passages transversaux interrompent le noyau. Les deux dernières
        # travées accueillent un escalier traversant, accessible des deux côtés.
        for i in range(count-2):
            q = local(i, CORE, inward=True)
            if i in (count//2, count-3):
                q.box(-.08, .08, .16, CORE-.08)
                continue
            if i in (0, 1):
                q.put("MONTE-LIT", .4, .1)
                q.label(f"ML-{code}{letter}{i+1}", 2.1, -.55, .25)
            else:
                room(q, code, f"{code}-N{letter}{i+1:02}", SUPPORT[(i+side) % len(SUPPORT)], 1, CORE)

        corridor = local(0, CORE+HALL/2)
        for lot, offset in (("CVC", 0), ("FLUIDES", .8), ("COURANT-FORT", .75)):
            corridor.on(code+"-"+lot).line(0, offset, end, offset)
        for i in range(count):
            x = BAY*(i+.5)
            corridor.on(code+"-ECLAIRAGE").put("DALLE-LED", x, 0)
            corridor.on(code+"-CVC").put("DIFFUSEUR-60", x+1, 0)
            if i % 6 == 3:
                corridor.on("SIGNAL").label(f"CIRC. {code}-{letter}   /   {title}", x, 0, .43, 90)
        for i in range(0, count+1, 2):
            x = i*BAY
            for y in (CORE+.15, HALF-.2):
                p.on(code+"-STRUCTURE").box(x-.22, side*y-.22, .44, .44, True)
            if side == 1 and i < count:
                p.on(code+"-COTES").dimension(x, x+2*BAY, HALF+2)
    for j in (0, 1):
        p.put("ESCALIER-U", end-8+j*4, -3.8)
    p.on("COTATIONS").dimension(0, end, HALF+4.1)
    p.on("SIGNAL").label(f"AILE {code}   /   {title}", end+2, 0, .95)
    if revision == "B" and code == "D":
        p.on("REV-B-EXTENSION").label("EXTENSION   + 16.80 m", end+4.2, 0, .52)


def gallery(space):
    """Rue intérieure de 5,60 m, avec hall d'entrée et sorties vers les jardins."""
    register(space.doc, "R")
    p = Pen(space, "NOYAUX")
    for x in (0, 84, 168, 252):
        # Les circulations des ailes débouchent librement de part et d'autre du noyau.
        for sign in (-1, 1):
            q = Pen(space, "NOYAUX", Frame(x, sign*2.8, 0, 1, sign))
            q.put("ESCALIER-U", -1.8, 3.8)
            for side in (-1, 1):
                q.put("MONTE-LIT", side*8.6, 1.4, 0, side)
                q.put("MONTE-LIT", side*12.4, 1.4, 0, side)
                q.on("R-MOBILIER").put("ATTENTE-6", side*8.6, 10, 0, side)
                q.on("R-MOBILIER").put("ATTENTE-6", side*12.4, 10, 0, side)
                q.on("R-MURS").box(side*HALF-.1, 0, .2, 14)
    for k in range(3):
        origin = HALF+84*k
        for sign in (-1, 1):
            for i in range(0, 12, 2):
                q = Pen(space, "R-MURS", Frame(origin+i*BAY, sign*2.8, 0, 1, sign))
                if k == 1 and i in (2, 4, 6, 8):
                    # Hall transparent. Les deux baies centrales sont escamotables.
                    for j in range(2):
                        if i+j not in (5, 6):
                            q.put("BAIE-360", .3+j*BAY, 14)
                        q.on("POTEAUX").box(j*BAY-.18, 13.82, .36, .36, True)
                    if i in (2, 8):
                        for y in (3, 5, 7):
                            q.on("R-MOBILIER").put("ATTENTE-8", 1.8, y)
                    if i == 8:
                        q.box(8.32, 0, .16, 14)
                    continue
                use = ("REUNION", "FORMATION", "ATTENTE")[i//2 % 3]
                room(q, "R", f"R-{k+1}{'N' if sign > 0 else 'S'}{i+1:02}", use, 2, 14)
    for i in range(35):
        x = -HALF+i*2*BAY
        for sign in (-1, 1):
            p.on("POTEAUX").box(x-.22, sign*2.8-.22, .44, .44, True)
            p.on("R-ECLAIRAGE").put("DALLE-LED", x, sign*1.6)
            p.on("R-CVC").put("DIFFUSEUR-60", x+1, sign*1.6)
    for x in (-HALF, 252+HALF):
        p.on("VERRIERE").box(x-.1, -2.8, .2, 5.6)
    for x in (42, 210):
        p.on("SIGNAL").label("GALERIE   /   LIAISON INTERSERVICES", x, 0, .7)
    p.on("SIGNAL").label("HALL CENTRAL", 126, 0, 1.25)
    p.on("SIGNAL").label("ACCUEIL", 126, -9, .65)
    p.on("R-MENUISERIE").box(122.5, -8, 7, .8)
    for x in (123, 125, 127):
        p.on("R-MOBILIER").put("SIEGE", x, -6.8)


def build(doc, revision):
    for name, color in LOTS.items():
        layer(doc, name, color)
    if revision == "B":
        layer(doc, "REV-B-EXTENSION", 32)
        layer(doc, "REV-B-GTB-SONDES", 12)
    space = doc.modelspace()
    gallery(space)
    for spec in WINGS:
        wing_plan(space, spec, revision)
    if revision == "B":
        sensors = Pen(space, "REV-B-GTB-SONDES")
        for i in range(8, 12):
            y = -HALF-(i+.5)*BAY
            sensors.put("DETECTEUR", 92.4, y)
            sensors.label(f"GTB-CO2-E{i+1:02}", 94.2, y, .22)
